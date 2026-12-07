// SPDX-License-Identifier: GPL-2.0
/*
 * Sleep helper for the Lenovo IdeaPad Slim 3 15Q8X10 (Snapdragon X1-26-100).
 *
 * 1. ADSP standby message. The audio DSP runs a power-limits timer that wakes
 *    it about 100 times a second until it is told the system is in standby.
 *    Windows sends a MODERN_STANDBY_STATE message on the rpmsg channel
 *    APPS_ADSP_PWR_LMTS_GLINK_PORT: six little-endian u32
 *    { 24, 1, 1, state, 0, 0 } with state 1 on entry and 0 on exit.
 *    This driver binds to that channel and sends it from a PM notifier,
 *    before devices suspend and after they resume.
 *
 * 2. AOSS sleep (XO shutdown) block. On this SoC family long sleeps in AOSD
 *    end in a hard reset about once an hour. With block_aosd=1 (default) the
 *    module asks the AOSS over QMP not to enter it; CX collapse and DDR
 *    low-power mode stay allowed. Unloading the module allows it again.
 *
 * 3. TCSR crystal-oscillator vote. The TCSR clock controller node is also a
 *    "syscon"; the syscon core takes its first clock (the RPMh XO) as the
 *    register clock and keeps it prepared forever, which pins an XO vote.
 *    With release_tcsr_xo=1 (default) the module detaches that clock from
 *    the syscon regmap once at load. The TCSR clock provider keeps its own
 *    reference to XO for the clocks it actually hands out.
 *
 * Message formats as documented by the x1e-sleep and linux-zenbook-a14
 * projects; this is an independent implementation.
 */
#include <linux/mfd/syscon.h>
#include <linux/module.h>
#include <linux/mutex.h>
#include <linux/of.h>
#include <linux/of_platform.h>
#include <linux/platform_device.h>
#include <linux/regmap.h>
#include <linux/rpmsg.h>
#include <linux/soc/qcom/qcom_aoss.h>
#include <linux/suspend.h>

#define PWR_LMTS_CHANNEL	"APPS_ADSP_PWR_LMTS_GLINK_PORT"
#define MSG_LEN			24
#define MSG_TYPE_STANDBY	1
#define MSG_VERSION		1

static bool block_aosd = true;
module_param(block_aosd, bool, 0444);
MODULE_PARM_DESC(block_aosd, "Keep the AOSS out of XO shutdown (default: on)");

static bool adsp_standby = true;
module_param(adsp_standby, bool, 0644);
MODULE_PARM_DESC(adsp_standby, "Send the ADSP standby message around suspend (default: on)");

static bool release_tcsr_xo = true;
module_param(release_tcsr_xo, bool, 0444);
MODULE_PARM_DESC(release_tcsr_xo, "Drop the XO clock the syscon core holds for TCSR (default: on)");

static DEFINE_MUTEX(rpdev_lock);
static struct rpmsg_device *pwr_lmts_rpdev;
static struct platform_device *aoss_pdev;

static int send_standby_state(u32 state)
{
	__le32 msg[MSG_LEN / sizeof(__le32)] = {
		cpu_to_le32(MSG_LEN), cpu_to_le32(MSG_TYPE_STANDBY),
		cpu_to_le32(MSG_VERSION), cpu_to_le32(state), 0, 0,
	};
	int ret = -ENODEV;

	mutex_lock(&rpdev_lock);
	if (pwr_lmts_rpdev)
		ret = rpmsg_send(pwr_lmts_rpdev->ept, msg, sizeof(msg));
	mutex_unlock(&rpdev_lock);

	if (ret)
		pr_warn("slim3x_standby: standby state %u not sent: %d\n", state, ret);
	return ret;
}

static int pm_notify(struct notifier_block *nb, unsigned long action, void *data)
{
	if (!adsp_standby)
		return NOTIFY_DONE;

	switch (action) {
	case PM_SUSPEND_PREPARE:
		send_standby_state(1);
		break;
	case PM_POST_SUSPEND:
		send_standby_state(0);
		break;
	}
	return NOTIFY_DONE;
}

static struct notifier_block pm_nb = {
	.notifier_call = pm_notify,
};

static int pwr_lmts_cb(struct rpmsg_device *rpdev, void *data, int len,
		       void *priv, u32 src)
{
	dev_dbg(&rpdev->dev, "%d-byte message from ADSP\n", len);
	return 0;
}

static int pwr_lmts_probe(struct rpmsg_device *rpdev)
{
	mutex_lock(&rpdev_lock);
	pwr_lmts_rpdev = rpdev;
	mutex_unlock(&rpdev_lock);
	dev_info(&rpdev->dev, "ADSP power-limits channel bound\n");
	return 0;
}

static void pwr_lmts_remove(struct rpmsg_device *rpdev)
{
	mutex_lock(&rpdev_lock);
	if (pwr_lmts_rpdev == rpdev)
		pwr_lmts_rpdev = NULL;
	mutex_unlock(&rpdev_lock);
}

static const struct rpmsg_device_id pwr_lmts_ids[] = {
	{ .name = PWR_LMTS_CHANNEL },
	{ }
};
MODULE_DEVICE_TABLE(rpmsg, pwr_lmts_ids);

static struct rpmsg_driver pwr_lmts_driver = {
	.drv.name = "slim3x_adsp_pwr_lmts",
	.id_table = pwr_lmts_ids,
	.probe = pwr_lmts_probe,
	.remove = pwr_lmts_remove,
	.callback = pwr_lmts_cb,
};

static int aoss_sleep(bool allow)
{
	struct qmp *qmp;
	int ret;

	if (!aoss_pdev)
		return -ENODEV;
	qmp = platform_get_drvdata(aoss_pdev);
	if (!qmp)
		return -EPROBE_DEFER;
	ret = qmp_send(qmp, "{class: aoss_slp, res: sleep, val: %s}",
		       allow ? "enable" : "disable");
	if (ret)
		pr_warn("slim3x_standby: AOSS sleep %s failed: %d\n",
			allow ? "enable" : "disable", ret);
	return ret;
}

static int aoss_block_init(void)
{
	struct device_node *np;

	np = of_find_compatible_node(NULL, NULL, "qcom,aoss-qmp");
	if (!np)
		return -ENODEV;
	aoss_pdev = of_find_device_by_node(np);
	of_node_put(np);
	if (!aoss_pdev)
		return -ENODEV;
	return aoss_sleep(false);
}

static void tcsr_xo_release(void)
{
	struct device_node *np;
	struct regmap *map;

	np = of_find_compatible_node(NULL, NULL, "qcom,x1e80100-tcsr");
	if (!np || !of_device_is_compatible(np, "syscon")) {
		of_node_put(np);
		pr_info("slim3x_standby: no TCSR syscon node\n");
		return;
	}
	map = syscon_node_to_regmap(np);
	of_node_put(np);
	if (IS_ERR(map)) {
		pr_warn("slim3x_standby: TCSR regmap: %ld\n", PTR_ERR(map));
		return;
	}
	regmap_mmio_detach_clk(map);
	pr_info("slim3x_standby: released the XO clock held by the TCSR syscon\n");
}

static int __init slim3x_standby_init(void)
{
	int ret;

	if (release_tcsr_xo)
		tcsr_xo_release();

	if (block_aosd) {
		ret = aoss_block_init();
		if (ret)
			pr_warn("slim3x_standby: AOSD block not applied: %d\n", ret);
		else
			pr_info("slim3x_standby: AOSD (XO shutdown) blocked\n");
	}

	ret = register_rpmsg_driver(&pwr_lmts_driver);
	if (ret)
		goto err_aoss;
	ret = register_pm_notifier(&pm_nb);
	if (ret)
		goto err_rpmsg;
	return 0;

err_rpmsg:
	unregister_rpmsg_driver(&pwr_lmts_driver);
err_aoss:
	if (aoss_pdev) {
		aoss_sleep(true);
		put_device(&aoss_pdev->dev);
	}
	return ret;
}

static void __exit slim3x_standby_exit(void)
{
	unregister_pm_notifier(&pm_nb);
	unregister_rpmsg_driver(&pwr_lmts_driver);
	if (aoss_pdev) {
		if (block_aosd)
			aoss_sleep(true);
		put_device(&aoss_pdev->dev);
	}
}

module_init(slim3x_standby_init);
module_exit(slim3x_standby_exit);

MODULE_DESCRIPTION("Lenovo IdeaPad Slim 3x sleep helper: ADSP standby message, AOSS sleep block");
MODULE_LICENSE("GPL");
MODULE_SOFTDEP("pre: qcom_aoss");
