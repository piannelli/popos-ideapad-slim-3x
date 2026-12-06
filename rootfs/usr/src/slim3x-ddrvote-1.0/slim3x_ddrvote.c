// SPDX-License-Identifier: GPL-2.0
#define pr_fmt(fmt) KBUILD_MODNAME ": " fmt
/*
 * Hold a bandwidth vote on the memory interconnect paths (CPU -> LLCC and
 * LLCC -> DDR) of Snapdragon X laptops.
 *
 * Mainline has no memory-latency governor for this SoC, and the bandwidth
 * monitors keep the DDR vote near the bottom of its range. Random-access
 * latency to RAM is then about 225 ns; with a maximum vote it is about
 * 159 ns (Lenovo IdeaPad Slim 3 15Q8X10, kernel 7.2).
 *
 * The vote is dropped across system suspend. Write 0 to
 * /sys/module/slim3x_ddrvote/parameters/kbps to drop it at run time.
 */
#include <linux/device.h>
#include <linux/interconnect.h>
#include <linux/module.h>
#include <linux/mutex.h>
#include <linux/platform_device.h>
#include <linux/suspend.h>

/* The bwmon devices already describe the paths we want in the device tree. */
static const char * const ddrvote_devs[] = {
	"24091000.pmu",	/* LLCC -> DDR */
	"240b5400.pmu",	/* CPU cluster -> LLCC */
	"240b6400.pmu",
};

static struct icc_path *ddrvote_paths[ARRAY_SIZE(ddrvote_devs)];
static DEFINE_MUTEX(ddrvote_lock);
static unsigned int kbps = 16896000;
static bool ddrvote_ready;
static bool ddrvote_suspended;

static void ddrvote_apply(unsigned int value)
{
	int i, ret;

	for (i = 0; i < ARRAY_SIZE(ddrvote_paths); i++) {
		if (!ddrvote_paths[i])
			continue;
		ret = icc_set_bw(ddrvote_paths[i], value, value);
		if (ret)
			pr_warn("%s: vote %u kBps failed: %d\n", ddrvote_devs[i], value, ret);
	}
}

static int ddrvote_set_kbps(const char *val, const struct kernel_param *kp)
{
	int ret;

	mutex_lock(&ddrvote_lock);
	ret = param_set_uint(val, kp);
	if (!ret && ddrvote_ready && !ddrvote_suspended)
		ddrvote_apply(kbps);
	mutex_unlock(&ddrvote_lock);
	return ret;
}

static const struct kernel_param_ops ddrvote_kbps_ops = {
	.set = ddrvote_set_kbps,
	.get = param_get_uint,
};
module_param_cb(kbps, &ddrvote_kbps_ops, &kbps, 0644);
MODULE_PARM_DESC(kbps, "Bandwidth vote in kBps held on each path (0 = none)");

static int ddrvote_pm_notify(struct notifier_block *nb, unsigned long action, void *data)
{
	mutex_lock(&ddrvote_lock);
	switch (action) {
	case PM_SUSPEND_PREPARE:
	case PM_HIBERNATION_PREPARE:
		ddrvote_suspended = true;
		ddrvote_apply(0);
		break;
	case PM_POST_SUSPEND:
	case PM_POST_HIBERNATION:
		ddrvote_suspended = false;
		ddrvote_apply(kbps);
		break;
	}
	mutex_unlock(&ddrvote_lock);
	return NOTIFY_OK;
}

static struct notifier_block ddrvote_pm_nb = {
	.notifier_call = ddrvote_pm_notify,
};

static void ddrvote_put_paths(void)
{
	int i;

	for (i = 0; i < ARRAY_SIZE(ddrvote_paths); i++) {
		if (ddrvote_paths[i])
			icc_put(ddrvote_paths[i]);
		ddrvote_paths[i] = NULL;
	}
}

static int __init ddrvote_init(void)
{
	int i, found = 0, ret;

	for (i = 0; i < ARRAY_SIZE(ddrvote_devs); i++) {
		struct device *dev;
		struct icc_path *path;

		dev = bus_find_device_by_name(&platform_bus_type, NULL, ddrvote_devs[i]);
		if (!dev)
			continue;
		path = of_icc_get_by_index(dev, 0);
		put_device(dev);
		if (IS_ERR_OR_NULL(path))
			continue;
		ddrvote_paths[i] = path;
		found++;
	}
	/* Interconnect providers not up yet (or not this SoC): let the caller retry. */
	if (!found)
		return -EAGAIN;

	ret = register_pm_notifier(&ddrvote_pm_nb);
	if (ret) {
		ddrvote_put_paths();
		return ret;
	}
	mutex_lock(&ddrvote_lock);
	ddrvote_ready = true;
	ddrvote_apply(kbps);
	mutex_unlock(&ddrvote_lock);
	pr_info("holding %u kBps on %d memory path(s)\n", kbps, found);
	return 0;
}

static void __exit ddrvote_exit(void)
{
	unregister_pm_notifier(&ddrvote_pm_nb);
	mutex_lock(&ddrvote_lock);
	ddrvote_ready = false;
	mutex_unlock(&ddrvote_lock);
	ddrvote_put_paths();
}

module_init(ddrvote_init);
module_exit(ddrvote_exit);
MODULE_LICENSE("GPL");
MODULE_DESCRIPTION("Hold a memory interconnect vote on Snapdragon X laptops");
