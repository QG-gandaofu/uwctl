/* SPDX-License-Identifier: GPL-2.0-or-later WITH Linux-syscall-note */
/*
 * ioctl interface of /dev/uwec, shared by kernel/uwec.c and
 * crates/uwec-linux/src/ioctl.rs, where the numbers are mirrored.
 */
#ifndef _UWEC_IOCTL_H
#define _UWEC_IOCTL_H

#include <linux/ioctl.h>
#include <linux/types.h>

/* one register: the address goes in, and the value read or to be written */
struct uwec_reg {
	__u32 addr;
	__u32 value;
};

/* what UWEC_IOC_INFO returns: the interface version and the path in use */
#define UWEC_INFO_VERSION	0x000000ff
#define UWEC_INFO_PATH_ACPI	0x00000100	/* ECRR / ECRW of INOU0000 */
#define UWEC_INFO_PATH_WMI	0x00000200	/* GetSetULong */

#define UWEC_IOC_MAGIC	'U'
#define UWEC_IOC_INFO	_IOR(UWEC_IOC_MAGIC, 0x00, __u32)
#define UWEC_IOC_READ	_IOWR(UWEC_IOC_MAGIC, 0x01, struct uwec_reg)
#define UWEC_IOC_WRITE	_IOW(UWEC_IOC_MAGIC, 0x02, struct uwec_reg)

#endif /* _UWEC_IOCTL_H */
