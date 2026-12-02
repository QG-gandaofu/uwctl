// SPDX-License-Identifier: GPL-2.0-or-later
/*
 * uwec: one register of the Uniwill EC at a time, for uwctl.
 *
 * The firmware offers two ways to an EC register. The ACPI methods ECRR
 * (read) and ECRW (write) of the device INOU0000 take a few milliseconds
 * each and are what the mainline uniwill-laptop driver uses; the WMI
 * method GetSetULong takes about 125 ms and is the only one Windows has.
 * The ACPI methods are used when they exist and the WMI method otherwise.
 * Neither device is bound here, so this module can be loaded next to
 * uniwill-laptop.
 *
 * The module is only a pipe. Which registers may be written is decided by
 * the user-space program (uwctl keeps the allow-list), and the device node
 * belongs to root.
 */

#define pr_fmt(fmt) KBUILD_MODNAME ": " fmt

#include <linux/acpi.h>
#include <linux/delay.h>
#include <linux/errno.h>
#include <linux/fs.h>
#include <linux/init.h>
#include <linux/limits.h>
#include <linux/miscdevice.h>
#include <linux/module.h>
#include <linux/mutex.h>
#include <linux/slab.h>
#include <linux/string.h>
#include <linux/types.h>
#include <linux/uaccess.h>
#include <linux/wmi.h>

#include "uwec_ioctl.h"

#define UWEC_WMI_GUID		"ABBC0F6F-8EA1-11D1-00A0-C90629100000"
#define UWEC_WMI_METHOD		0x04
#define UWEC_WMI_READ		0x0100
#define UWEC_WMI_FAILURE	0xfefefefe

/* the EC RAM ends at 0xFFF */
#define UWEC_ADDR_MAX		0xfff

/* the pause the OEM software keeps after every access */
#define UWEC_EC_DELAY_US	6000

enum uwec_path {
	UWEC_PATH_NONE = 0,
	UWEC_PATH_ACPI,
	UWEC_PATH_WMI,
};

/* the ACPI device is held, not bound, so that the handle stays valid */
static struct acpi_device *uwec_adev;
static acpi_handle uwec_handle;
static enum uwec_path uwec_path;
static DEFINE_MUTEX(uwec_lock);

static bool use_wmi;
module_param(use_wmi, bool, 0444);
MODULE_PARM_DESC(use_wmi, "Use the WMI method even where the ACPI methods exist");

static int uwec_acpi_read(u32 addr, u32 *value)
{
	union acpi_object arg = {
		.integer = {
			.type = ACPI_TYPE_INTEGER,
			.value = addr,
		},
	};
	struct acpi_object_list input = {
		.pointer = &arg,
		.count = 1,
	};
	unsigned long long ret;
	acpi_status status;

	status = acpi_evaluate_integer(uwec_handle, "ECRR", &input, &ret);
	if (ACPI_FAILURE(status))
		return -EIO;

	/* a register holds a byte; anything else is not a reading */
	if (ret > U8_MAX)
		return -ENXIO;

	*value = ret;

	return 0;
}

static int uwec_acpi_write(u32 addr, u32 value)
{
	union acpi_object args[2] = {
		{
			.integer = {
				.type = ACPI_TYPE_INTEGER,
				.value = addr,
			},
		},
		{
			.integer = {
				.type = ACPI_TYPE_INTEGER,
				.value = value,
			},
		},
	};
	struct acpi_object_list input = {
		.pointer = args,
		.count = 2,
	};
	acpi_status status;

	status = acpi_evaluate_object(uwec_handle, "ECRW", &input, NULL);
	if (ACPI_FAILURE(status))
		return -EIO;

	return 0;
}

/* GetSetULong: the address, 16 bits of data and the operation in one 64-bit
 * argument (bits 32..47 hold the operation, 0x0100 reads); a 32-bit value
 * comes back. */
static int uwec_wmi_call(u64 arg, u32 *ret)
{
	struct acpi_buffer in = {
		.length = sizeof(arg),
		.pointer = &arg,
	};
	struct acpi_buffer out = { ACPI_ALLOCATE_BUFFER, NULL };
	union acpi_object *obj;
	acpi_status status;
	int err = 0;

	status = wmi_evaluate_method(UWEC_WMI_GUID, 0, UWEC_WMI_METHOD, &in, &out);
	if (ACPI_FAILURE(status)) {
		err = -EIO;
		goto out;
	}

	obj = out.pointer;
	if (obj && obj->type == ACPI_TYPE_BUFFER && obj->buffer.length >= sizeof(*ret)) {
		memcpy(ret, obj->buffer.pointer, sizeof(*ret));
	} else if (obj && obj->type == ACPI_TYPE_INTEGER) {
		*ret = (u32)obj->integer.value;
	} else {
		err = -EIO;
	}

out:
	kfree(obj);
	return err;
}

/* Both paths go through here, one access at a time, with the firmware's
 * pause after each. */
static int uwec_access(u32 addr, u32 *value, bool write)
{
	u64 arg = addr;
	u32 ret = 0;
	int err;

	mutex_lock(&uwec_lock);

	if (uwec_path == UWEC_PATH_ACPI) {
		err = write ? uwec_acpi_write(addr, *value) : uwec_acpi_read(addr, &ret);
		if (!err && !write)
			*value = ret;
	} else {
		if (write)
			arg |= (u64)(*value) << 16;
		else
			arg |= (u64)UWEC_WMI_READ << 32;

		err = uwec_wmi_call(arg, &ret);
		if (!err && ret == UWEC_WMI_FAILURE)
			err = -EIO;
		if (!err && !write)
			*value = ret & U8_MAX;
	}

	usleep_range(UWEC_EC_DELAY_US, UWEC_EC_DELAY_US * 2);
	mutex_unlock(&uwec_lock);

	return err;
}

static long uwec_ioctl(struct file *file, unsigned int cmd, unsigned long arg)
{
	struct uwec_reg reg;
	u32 info;
	void __user *up = u64_to_user_ptr(arg);
	long err = 0;

	switch (cmd) {
	case UWEC_IOC_INFO:
		info = 1 | (uwec_path == UWEC_PATH_ACPI ? UWEC_INFO_PATH_ACPI : UWEC_INFO_PATH_WMI);
		return copy_to_user(up, &info, sizeof(info)) ? -EFAULT : 0;
	case UWEC_IOC_READ:
	case UWEC_IOC_WRITE:
		break;
	default:
		return -ENOTTY;
	}

	if (copy_from_user(&reg, up, sizeof(reg)))
		return -EFAULT;
	if (reg.addr > UWEC_ADDR_MAX)
		return -EINVAL;
	if (cmd == UWEC_IOC_WRITE && reg.value > U8_MAX)
		return -EINVAL;

	err = uwec_access(reg.addr, &reg.value, cmd == UWEC_IOC_WRITE);
	if (!err && cmd == UWEC_IOC_READ && copy_to_user(up, &reg, sizeof(reg)))
		err = -EFAULT;

	return err;
}

static const struct file_operations uwec_fops = {
	.owner = THIS_MODULE,
	.unlocked_ioctl = uwec_ioctl,
	.compat_ioctl = compat_ptr_ioctl,
};

static struct miscdevice uwec_misc = {
	.minor = MISC_DYNAMIC_MINOR,
	.name = "uwec",
	.fops = &uwec_fops,
	.mode = 0600,
};

static int __init uwec_init(void)
{
	u32 value;
	int err;

	if (!use_wmi) {
		uwec_adev = acpi_dev_get_first_match_dev("INOU0000", NULL, -1);
		if (uwec_adev) {
			uwec_handle = acpi_device_handle(uwec_adev);
			if (acpi_has_method(uwec_handle, "ECRR") && acpi_has_method(uwec_handle, "ECRW"))
				uwec_path = UWEC_PATH_ACPI;
		}
	}

	if (uwec_path == UWEC_PATH_NONE && wmi_has_guid(UWEC_WMI_GUID))
		uwec_path = UWEC_PATH_WMI;

	if (uwec_path == UWEC_PATH_NONE) {
		pr_err("neither INOU0000 with ECRR/ECRW nor WMI GUID %s: not a Uniwill machine\n",
		       UWEC_WMI_GUID);
		if (uwec_adev)
			acpi_dev_put(uwec_adev);
		return -ENODEV;
	}

	err = misc_register(&uwec_misc);
	if (err)
		goto put_device;

	/* one reading tells at once whether the path answers; a failure here
	 * is reported, not fatal: the EC may still be waking at boot */
	err = uwec_access(0x0740, &value, false);
	if (err) {
		pr_warn("cannot read EC register 0x740 (%pe)\n", ERR_PTR(err));
	} else {
		pr_info("EC access through %s (/dev/uwec, root only); project id 0x%02X\n",
			uwec_path == UWEC_PATH_ACPI ? "the ACPI methods of INOU0000" : "the WMI method",
			value);
	}

	return 0;

put_device:
	if (uwec_adev)
		acpi_dev_put(uwec_adev);
	return err;
}

static void __exit uwec_exit(void)
{
	misc_deregister(&uwec_misc);

	if (uwec_adev)
		acpi_dev_put(uwec_adev);
}

module_init(uwec_init);
module_exit(uwec_exit);

MODULE_AUTHOR("uwctl contributors");
MODULE_DESCRIPTION("Uniwill EC register access for uwctl (/dev/uwec)");
MODULE_LICENSE("GPL");
