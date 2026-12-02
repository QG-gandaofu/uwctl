# SPDX-License-Identifier: GPL-2.0-or-later
# Out-of-tree build of the uwec module.
#   make                 build uwec.ko against the running kernel
#   sudo make install    install it (modules_install + depmod)
#   sudo modprobe uwec
# install.sh does the same through DKMS, so that the module follows kernel updates.
obj-m := uwec.o

KDIR ?= /lib/modules/$(shell uname -r)/build

all:
	$(MAKE) -C $(KDIR) M=$(CURDIR) modules

install: all
	$(MAKE) -C $(KDIR) M=$(CURDIR) modules_install
	depmod -a

clean:
	$(MAKE) -C $(KDIR) M=$(CURDIR) clean

.PHONY: all install clean
