// SPDX-License-Identifier: GPL-2.0-or-later
/*
 * ghelper_acer: the Acer WMI calls G-Helper Acer makes on the Acer Nitro AN16-41, and nothing else.
 *
 * The calls, values and order are those of the Windows build (rust/src/acer.rs), whose method IDs and
 * encodings come from the Linux acer-wmi drivers (facer.c, Linuwu-Sense). The firmware copies each input
 * buffer as it is (WMBH and WMAA in the ACPI tables). The module binds to the gaming WMI GUID beside the
 * kernel's acer_wmi, which does not use that GUID on this model, and registers no platform profile (amd_pmf
 * has it). The keyboard backlight timeout is a method of APGeAction, another Acer GUID, which it calls by
 * GUID as acer_wmi does.
 *
 * Write-only files in the gaming WMI device's directory, /sys/bus/wmi/devices/7A4DDFE7-5B5D-40B4-8595-
 * 4408E0CC7F56 on 6.12, with the instance number appended (-11) on 7.2:
 *   profile    quiet, balanced, performance, turbo or eco: SetGamingMiscSetting, else SetGamingProfile
 *   fan_speed  "cpu,gpu" in percent; 0 hands that fan back to EC automatic control
 *   kb_zones   1: GetGamingSysInfo(0), then SetGamingLED enables the four keyboard zones
 *   kb_color   RRGGBB: SetGamingRgbKb on each zone
 *   kb_timeout 1 or 0: APGeAction SetFunction turns the firmware's 30-second backlight timeout on or off
 * A write fails with EIO when a call fails or the firmware refuses it. The "ghelper_acer" hwmon device has
 * the CPU (temp1) and GPU (temp2) temperatures.
 */

#include <linux/cleanup.h>
#include <linux/delay.h>
#include <linux/dmi.h>
#include <linux/hwmon.h>
#include <linux/module.h>
#include <linux/mutex.h>
#include <linux/slab.h>
#include <linux/sysfs.h>
#include <linux/wmi.h>

#define GAMING_GUID "7A4DDFE7-5B5D-40B4-8595-4408E0CC7F56"
#define APGE_GUID "61EF69EA-865C-4BC3-A502-A0DEBA0CB531"

/* AcerGamingFunction methods */
#define SET_GAMING_PROFILE	1
#define SET_GAMING_LED		2
#define GET_GAMING_SYS_INFO	5
#define SET_GAMING_RGB_KB	6
#define SET_GAMING_FAN_BEHAVIOR	14
#define SET_GAMING_FAN_SPEED	16
#define SET_GAMING_MISC_SETTING	22

/*
 * APGeAction SetFunction: the keyboard backlight timeout is device 0x0008 of hotkey 0x84; 30 (seconds) in
 * bits 40-47 turns it on. The values of Linuwu-Sense.
 */
#define APGE_SET_FUNCTION	1
#define KB_TIMEOUT_ON		0x1E0000088402ULL
#define KB_TIMEOUT_OFF		0x88402ULL

/* SetGamingFanBehavior values; SetGamingFanSpeed takes the percent in bits 8-15 and the fan's index */
#define FAN_MAX			0x820009
#define FAN_AUTO		0x410009
#define FAN_CUSTOM_MIXED	0xC30009
#define FAN_CUSTOM_CPU		0x400008
#define FAN_CUSTOM_CPU_STEP2	0x30001
#define FAN_CUSTOM_GPU		0x10001
#define FAN_CUSTOM_GPU_STEP2	0xC00008
#define FAN_INDEX_CPU		1
#define FAN_INDEX_GPU		4

/* GetGamingSysInfo: 0x0001 | sensor << 8 reads a sensor, in bits 8-23 of the result */
#define SENSOR_CPU		0x01
#define SENSOR_GPU		0x0A

static const struct {
	const char *name;
	u64 misc;	/* SetGamingMiscSetting: the platform profile setting (0x0B) and its value */
	u64 ec;		/* SetGamingProfile */
} profiles[] = {
	{ "quiet",       0x000B, 1 },
	{ "balanced",    0x010B, 0 },
	{ "performance", 0x040B, 2 },
	{ "turbo",       0x050B, 3 },
	{ "eco",         0x060B, 4 },
};

struct ghacer {
	struct wmi_device *wdev;
	struct mutex lock;	/* one call sequence at a time */
};

/*
 * Calls a method with a raw input buffer, of the gaming device or, with a GUID, of that interface; *out is
 * the first 8 bytes of the result, little-endian.
 */
static int evaluate(struct ghacer *g, const char *guid, u32 method, const void *in, size_t len,
		    u64 *out)
{
	struct acpi_buffer input = { len, (void *)in };
	struct acpi_buffer output = { ACPI_ALLOCATE_BUFFER, NULL };
	union acpi_object *obj;
	acpi_status status;
	__le64 value = 0;

	if (guid)
		status = wmi_evaluate_method(guid, 0, method, &input, &output);
	else
		status = wmidev_evaluate_method(g->wdev, 0, method, &input, &output);
	if (ACPI_FAILURE(status))
		return -EIO;
	obj = output.pointer;
	if (obj && obj->type == ACPI_TYPE_BUFFER)
		memcpy(&value, obj->buffer.pointer, min_t(u32, obj->buffer.length, sizeof(value)));
	else if (obj && obj->type == ACPI_TYPE_INTEGER)
		value = cpu_to_le64(obj->integer.value);
	kfree(obj);
	*out = le64_to_cpu(value);
	return 0;
}

static int call(struct ghacer *g, u32 method, const void *in, size_t len, u64 *out)
{
	return evaluate(g, NULL, method, in, len, out);
}

/* A method with a u64 input, which succeeded when it returns 0 in the low 32 bits (as Windows checks). */
static int set(struct ghacer *g, u32 method, u64 value)
{
	__le64 in = cpu_to_le64(value);
	u64 ret;

	if (call(g, method, &in, sizeof(in), &ret) || (u32)ret)
		return -EIO;
	return 0;
}

static ssize_t profile_store(struct device *dev, struct device_attribute *attr, const char *buf,
			     size_t count)
{
	struct ghacer *g = dev_get_drvdata(dev);
	int i;

	for (i = 0; i < ARRAY_SIZE(profiles); i++) {
		if (!sysfs_streq(buf, profiles[i].name))
			continue;
		guard(mutex)(&g->lock);
		if (set(g, SET_GAMING_MISC_SETTING, profiles[i].misc) &&
		    set(g, SET_GAMING_PROFILE, profiles[i].ec))
			return -EIO;
		return count;
	}
	return -EINVAL;
}
static DEVICE_ATTR_WO(profile);

static int set_fans(struct ghacer *g, u64 cpu, u64 gpu)
{
	int err = 0;

	if (cpu == 100 && gpu == 100)
		return set(g, SET_GAMING_FAN_BEHAVIOR, FAN_MAX);
	if (!cpu && !gpu)
		return set(g, SET_GAMING_FAN_BEHAVIOR, FAN_AUTO);
	if (cpu && gpu) {
		err |= set(g, SET_GAMING_FAN_BEHAVIOR, FAN_CUSTOM_MIXED);
		msleep(50);
		err |= set(g, SET_GAMING_FAN_SPEED, cpu << 8 | FAN_INDEX_CPU);
		msleep(50);
		err |= set(g, SET_GAMING_FAN_SPEED, gpu << 8 | FAN_INDEX_GPU);
	} else if (cpu) {
		err |= set(g, SET_GAMING_FAN_BEHAVIOR, FAN_CUSTOM_CPU);
		msleep(50);
		err |= set(g, SET_GAMING_FAN_BEHAVIOR, FAN_CUSTOM_CPU_STEP2);
		msleep(50);
		err |= set(g, SET_GAMING_FAN_SPEED, cpu << 8 | FAN_INDEX_CPU);
	} else {
		err |= set(g, SET_GAMING_FAN_BEHAVIOR, FAN_CUSTOM_GPU);
		msleep(50);
		err |= set(g, SET_GAMING_FAN_BEHAVIOR, FAN_CUSTOM_GPU_STEP2);
		msleep(50);
		err |= set(g, SET_GAMING_FAN_SPEED, gpu << 8 | FAN_INDEX_GPU);
	}
	return err ? -EIO : 0;
}

static ssize_t fan_speed_store(struct device *dev, struct device_attribute *attr, const char *buf,
			       size_t count)
{
	struct ghacer *g = dev_get_drvdata(dev);
	unsigned int cpu, gpu;

	if (sscanf(buf, "%u,%u", &cpu, &gpu) != 2 || cpu > 100 || gpu > 100)
		return -EINVAL;
	guard(mutex)(&g->lock);
	return set_fans(g, cpu, gpu) ?: count;
}
static DEVICE_ATTR_WO(fan_speed);

static ssize_t kb_zones_store(struct device *dev, struct device_attribute *attr, const char *buf,
			      size_t count)
{
	/* 8 | 15 << 40, little-endian in 12 bytes, as Windows passes it (a UInt8[] there) */
	static const u8 zones[12] = { 0x08, 0, 0, 0, 0, 0x0F };
	struct ghacer *g = dev_get_drvdata(dev);
	__le64 zero = 0;
	u64 ret;

	if (!sysfs_streq(buf, "1"))
		return -EINVAL;
	guard(mutex)(&g->lock);
	/* The firmware needs this query first */
	call(g, GET_GAMING_SYS_INFO, &zero, sizeof(zero), &ret);
	if (call(g, SET_GAMING_LED, zones, sizeof(zones), &ret) || (u32)ret)
		return -EIO;
	return count;
}
static DEVICE_ATTR_WO(kb_zones);

static ssize_t kb_color_store(struct device *dev, struct device_attribute *attr, const char *buf,
			      size_t count)
{
	struct ghacer *g = dev_get_drvdata(dev);
	u64 rgb, zone;
	int err = 0;

	if (kstrtou64(buf, 16, &rgb) || rgb > 0xFFFFFF)
		return -EINVAL;
	/* zone | R << 8 | G << 16 | B << 24 */
	rgb = (rgb >> 16 & 0xFF) << 8 | (rgb >> 8 & 0xFF) << 16 | (rgb & 0xFF) << 24;
	guard(mutex)(&g->lock);
	for (zone = 1; zone <= 8; zone <<= 1)
		err |= set(g, SET_GAMING_RGB_KB, zone | rgb);
	return err ? -EIO : count;
}
static DEVICE_ATTR_WO(kb_color);

static ssize_t kb_timeout_store(struct device *dev, struct device_attribute *attr, const char *buf,
				size_t count)
{
	struct ghacer *g = dev_get_drvdata(dev);
	__le64 in;
	u64 ret;

	if (sysfs_streq(buf, "1"))
		in = cpu_to_le64(KB_TIMEOUT_ON);
	else if (sysfs_streq(buf, "0"))
		in = cpu_to_le64(KB_TIMEOUT_OFF);
	else
		return -EINVAL;
	guard(mutex)(&g->lock);
	/* An error code and the EC's result come first, as acer_wmi reads them */
	if (evaluate(g, APGE_GUID, APGE_SET_FUNCTION, &in, sizeof(in), &ret) || (ret & 0xFFFF))
		return -EIO;
	return count;
}
static DEVICE_ATTR_WO(kb_timeout);

static struct attribute *ghacer_attrs[] = {
	&dev_attr_profile.attr,
	&dev_attr_fan_speed.attr,
	&dev_attr_kb_zones.attr,
	&dev_attr_kb_color.attr,
	&dev_attr_kb_timeout.attr,
	NULL
};
ATTRIBUTE_GROUPS(ghacer);

static int ghacer_read(struct device *dev, enum hwmon_sensor_types type, u32 attr, int channel,
		       long *val)
{
	struct ghacer *g = dev_get_drvdata(dev);
	__le64 in = cpu_to_le64(0x0001 | (channel ? SENSOR_GPU : SENSOR_CPU) << 8);
	u64 ret, t;

	guard(mutex)(&g->lock);
	if (call(g, GET_GAMING_SYS_INFO, &in, sizeof(in), &ret))
		return -EIO;
	/* As on Windows, 0 and 125 or more are no reading */
	t = (ret & 0xFFFF00) >> 8;
	if (!t || t >= 125)
		return -ENODATA;
	*val = t * 1000;
	return 0;
}

static umode_t ghacer_is_visible(const void *data, enum hwmon_sensor_types type, u32 attr,
				 int channel)
{
	return 0444;
}

static const struct hwmon_ops ghacer_hwmon_ops = {
	.is_visible = ghacer_is_visible,
	.read = ghacer_read,
};

static const struct hwmon_channel_info *const ghacer_hwmon_info[] = {
	HWMON_CHANNEL_INFO(temp, HWMON_T_INPUT, HWMON_T_INPUT),
	NULL
};

static const struct hwmon_chip_info ghacer_chip = {
	.ops = &ghacer_hwmon_ops,
	.info = ghacer_hwmon_info,
};

static int ghacer_probe(struct wmi_device *wdev, const void *context)
{
	struct device *hwmon;
	struct ghacer *g;

	/* The calls were only checked on this model */
	if (!dmi_match(DMI_SYS_VENDOR, "Acer") || !dmi_match(DMI_PRODUCT_NAME, "Nitro AN16-41"))
		return -ENODEV;
	g = devm_kzalloc(&wdev->dev, sizeof(*g), GFP_KERNEL);
	if (!g)
		return -ENOMEM;
	g->wdev = wdev;
	mutex_init(&g->lock);
	dev_set_drvdata(&wdev->dev, g);
	hwmon = devm_hwmon_device_register_with_info(&wdev->dev, "ghelper_acer", g, &ghacer_chip, NULL);
	return PTR_ERR_OR_ZERO(hwmon);
}

static const struct wmi_device_id ghacer_id_table[] = {
	{ .guid_string = GAMING_GUID },
	{ }
};
MODULE_DEVICE_TABLE(wmi, ghacer_id_table);

static struct wmi_driver ghacer_driver = {
	.driver = {
		.name = "ghelper_acer",
		.dev_groups = ghacer_groups,
	},
	.id_table = ghacer_id_table,
	.probe = ghacer_probe,
	.no_singleton = true,
};
module_wmi_driver(ghacer_driver);

MODULE_DESCRIPTION("Acer WMI calls of G-Helper Acer on the Nitro AN16-41");
MODULE_LICENSE("GPL");
