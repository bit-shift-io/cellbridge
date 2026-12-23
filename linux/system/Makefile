PREFIX ?= /usr
DESTDIR ?=

.PHONY: install
install:
	install -Dm755 cellbridge-linux $(DESTDIR)$(PREFIX)/lib/cellbridge/cellbridge-linux
	install -Dm644 cellbridge-linux.service $(DESTDIR)$(PREFIX)/lib/systemd/system/cellbridge-linux.service
	install -Dm644 cellbridge-linux@.service $(DESTDIR)$(PREFIX)/lib/systemd/system/cellbridge-linux@.service
	install -Dm644 cellbridge-autostart.service $(DESTDIR)$(PREFIX)/lib/systemd/user/cellbridge-autostart.service
	install -Dm644 50-cellbridge.rules $(DESTDIR)$(PREFIX)/share/polkit-1/rules.d/50-cellbridge.rules
	sed -i 's|/usr/lib/cellbridge|$(PREFIX)/lib/cellbridge|' \
		$(DESTDIR)$(PREFIX)/lib/systemd/system/cellbridge-linux.service \
		$(DESTDIR)$(PREFIX)/lib/systemd/system/cellbridge-linux@.service
