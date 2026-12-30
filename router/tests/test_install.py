"""Sandbox the complete setup/revert scripts; never execute router operations.

Only filesystem roots and external OpenWrt commands are replaced. Config files
use JSON fixtures understood by the UCI boundary double, so backups/restores use
real files and can be checked byte-for-byte.
"""
import json
import os
import shutil
from pathlib import Path
import subprocess
import tempfile
import time
import unittest

ROUTER = Path(__file__).resolve().parents[1]
KEY = "A" * 43 + "="
KEY2 = "B" * 43 + "="
PHONE_PRIVATE = "dwdtCnMYpX08FsFyUbJmRd9ML4frwJkqsXf7pR25LCo="
PHONE_PUBLIC = "hSDwCYkwp1R0i33ctD73Wg2/Og0mOBr066SpjqqbTmo="

OPENWRT_COMMAND = r'''#!/usr/bin/env python3
import base64, hashlib, json, os, pathlib, re, subprocess, sys
root = pathlib.Path(os.environ["SANDBOX"])
cmd, args = pathlib.Path(sys.argv[0]).name, sys.argv[1:]
with (root / "events").open("a") as out:
    out.write(cmd + " " + " ".join(args) + "\n")
cfgdir = root / "etc/config"
if cmd == "uci":
    while args and args[0].startswith("-"):
        option = args.pop(0)
        if option == "-c":
            cfgdir = pathlib.Path(args.pop(0))
    op = args.pop(0)
    if op == "batch":
        # Keys are passed on stdin, as in real setup (not logged here).
        line = sys.stdin.read().strip()
        op, value = line.split(" ", 1)
        args = [value.replace("'", "")]
    if op == "commit" and args[:1] == ["firewall"] and os.environ.get("FAIL_FIREWALL_COMMIT") == "1":
        sys.exit(1)
    if op in ("commit", "revert"):
        sys.exit(0)
    path, _, value = args[0].partition("=")
    parts = path.split(".")
    name = parts.pop(0)
    file = cfgdir / name
    data = json.loads(file.read_text()) if file.exists() else {}
    def resolve(section):
        match = re.fullmatch(r"@(\w+)\[(\d+)\]", section)
        if not match:
            return section
        matches = [k for k, v in data.items() if v["_type"] == match[1]]
        try:
            return matches[int(match[2])]
        except IndexError:
            sys.exit(1)
    sec = resolve(parts[0]) if parts else None
    field = parts[1] if len(parts) > 1 else "_type"
    if op == "get":
        try:
            got = data[sec][field]
        except KeyError:
            sys.exit(1)
        print(" ".join(got) if isinstance(got, list) else got)
    elif op == "show":
        for s, fields in data.items():
            print(f"{name}.{s}={fields['_type']}")
            for f, v in fields.items():
                if f != "_type":
                    print(f"{name}.{s}.{f}=" + repr(" ".join(v) if isinstance(v, list) else v))
    elif op == "add":
        sec = "cfg" + str(len(data))
        while sec in data:
            sec += "x"
        data[sec] = {"_type": args[1]}
        print(sec)
    elif op == "set":
        data.setdefault(sec, {})[field] = value
    elif op == "delete":
        try:
            if field == "_type":
                del data[sec]
            else:
                del data[sec][field]
        except KeyError:
            sys.exit(1)
    elif op == "add_list":
        old = data[sec].get(field, [])
        data[sec][field] = (old if isinstance(old, list) else [old]) + [value]
    elif op == "del_list":
        if name == "firewall" and os.environ.get("FAIL_FIREWALL_MEMBERSHIP") == "1":
            sys.exit(1)
        data[sec][field].remove(value)
    else:
        raise RuntimeError((op, args))
    if op not in ("get", "show"):
        file.write_text(json.dumps(data))
elif cmd == "cp":
    if os.environ.get("FAIL_BACKUP_COPY") == "1" and "cellbridge-backup/network" in args[-1]:
        pathlib.Path(args[-1]).write_text("partial copy")
        sys.exit(1)
    sys.exit(subprocess.run(["/usr/bin/cp", *args]).returncode)
elif cmd == "ip":
    needs_full = os.environ.get("IP_FULL_MISSING") == "1" and not (root / "ip-full-installed").exists()
    if needs_full and "-N" in args:
        print("ip: invalid option -- N", file=sys.stderr)
        sys.exit(1)
    if args == ["-Version"]:
        print("BusyBox ip" if needs_full else "ip utility, iproute2-test")
    elif "rule" in args and "del" in args:
        sys.exit(2)
    elif args[:2] == ["link", "show"]:
        data = json.loads((cfgdir / "network").read_text())
        iface = args[-1]
        if iface not in data:
            sys.exit(1)
        down = (root / f"{iface}-down").exists()
        flags = "POINTOPOINT,NOARP" + ("" if down else ",UP,LOWER_UP")
        state = "DOWN" if down else "UNKNOWN"
        print(f"44: {iface}: <{flags}> mtu 1420 qdisc noqueue state {state} mode DEFAULT group default qlen 1000")
    elif args[:3] == ["-4", "addr", "show"]:
        data = json.loads((cfgdir / "network").read_text())
        for address in data.get(args[-1], {}).get("addresses", []):
            print(f"inet {address}")
    elif "show" in args and "table" in args:
        if os.environ.get("ROUTE_INSPECTION_FAILURE") == "1":
            sys.exit(1)
        if os.environ.get("ROUTE_CONFLICT") == "1":
            print("default via 192.0.2.1 dev uplink table 51820 proto 4")
elif cmd == "wg":
    if args[0] == "genkey":
        count_file = root / "genkey-count"
        count = int(count_file.read_text()) + 1 if count_file.exists() else 1
        count_file.write_text(str(count))
        print("dwdtCnMYpX08FsFyUbJmRd9ML4frwJkqsXf7pR25LCo=" if count == 1 else base64.b64encode(bytes([count]) * 32).decode())
    elif args[0] == "genpsk":
        count_file = root / "genpsk-count"
        count = int(count_file.read_text()) + 1 if count_file.exists() else 1
        count_file.write_text(str(count))
        print("A" * 43 + "=" if count == 1 else base64.b64encode(bytes([count]) * 32).decode())
    elif args[0] == "pubkey":
        private = sys.stdin.read().strip()
        try:
            raw = base64.b64decode(private, validate=True)
            assert len(raw) == 32
        except Exception:
            sys.exit(1)
        print("hSDwCYkwp1R0i33ctD73Wg2/Og0mOBr066SpjqqbTmo=" if private == "dwdtCnMYpX08FsFyUbJmRd9ML4frwJkqsXf7pR25LCo=" else base64.b64encode(hashlib.sha256(raw).digest()).decode())
    elif args[0] == "show":
        data = json.loads((cfgdir / "network").read_text()) if (cfgdir / "network").exists() else {}
        wireguard = [name for name, section in data.items()
                     if section.get("_type") == "interface" and section.get("proto") == "wireguard"]
        if len(args) >= 2 and args[1] == "interfaces":
            print("\n".join(wireguard))
            sys.exit(0)
        iface = args[1] if len(args) >= 2 else None
        field = args[2] if len(args) >= 3 else None
        if field == "listen-port":
            print(data.get(iface, {}).get("listen_port", "0"))
            sys.exit(0)
        if field == "latest-handshakes":
            print("B" * 43 + "=\t" + os.environ.get("HANDSHAKE_EPOCH", "0"))
            sys.exit(0)
        print("B" * 43 + "=")
elif cmd == "id":
    print("0")
elif cmd == "qrencode":
    (root / "qr-payload").write_text(sys.stdin.read())
    if os.environ.get("FAIL_QR_RENDER") == "1":
        sys.exit(1)
    print("[QR]")
elif cmd == "opkg":
    if os.environ.get("https_proxy"):
        (root / "opkg-proxy").write_text(os.environ["https_proxy"])
    if os.environ.get("IP_FULL_MISSING") == "1":
        if args[:1] == ["install"] and "ip-full" in args:
            (root / "ip-full-installed").touch()
        sys.exit(0)
    sys.exit(1)  # Tests use existing dependencies; no installation is allowed.
elif cmd == "fw4":
    if os.environ.get("FAIL_FIREWALL_RELOAD") == "1":
        sys.exit(1)
elif cmd == "ifstatus":
    if os.environ.get("FAIL_IFSTATUS") == "1":
        sys.exit(1)
    up = args[0] in os.environ.get("KMWAN_UP_INTERFACES", "wan").split()
    print(json.dumps({"up": up}))
elif cmd == "jsonfilter":
    data = json.load(sys.stdin)
    assert args == ["-e", "@.up"]
    print("true" if data["up"] else "false")
elif cmd == "ifup":
    if args[:1] == ["wg0"]:
        (root / "wg0-ifup").write_text(" ".join(args))
        (root / "wg0-down").unlink(missing_ok=True)
elif cmd == "curl":
    if os.environ.get("NET_OFFLINE") == "1":
        sys.exit(28)
    print("200")
elif cmd == "wget":
    if os.environ.get("NET_OFFLINE") == "1":
        sys.exit(1)
elif cmd in ("ifdown", "modprobe", "logger", "logread", "sleep"):
    pass
else:
    raise RuntimeError((cmd, args))
'''


class InstallationTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        for directory in ("etc/config", "etc/init.d", "etc/ssl/certs", "usr/sbin", "input", "bin", "var/run"):
            (self.root / directory).mkdir(parents=True, exist_ok=True)
        originals = {
            "network": {
                "lan": {"_type": "interface", "proto": "static", "ipaddr": "192.0.2.1"},
                "wan": {"_type": "interface", "proto": "dhcp", "metric": "1"},
                "tethering": {"_type": "interface", "proto": "dhcp", "metric": "9"},
            },
            "firewall": {"lan_zone": {"_type": "zone", "name": "lan", "input": "ACCEPT"}},
            "dhcp": {"dns": {"_type": "dnsmasq", "server": ["192.0.2.53"]}},
            "kmwan": {
                "global": {"_type": "global", "enable": "1", "mode": "failover"},
                "usb": {"_type": "member", "interface": "tethering", "addr_type": "4", "metric": "9"},
                "wired": {"_type": "member", "interface": "wan", "addr_type": "4", "metric": "1"},
            },
        }
        self.originals = {}
        for name, value in originals.items():
            data = json.dumps(value).encode()
            (self.root / "etc/config" / name).write_bytes(data)
            self.originals[name] = data
        (self.root / "etc/ssl/certs/ca-certificates.crt").write_text("fixture CA bundle")
        self.env = {**os.environ, "SANDBOX": str(self.root),
                    "PATH": f"{self.root / 'bin'}:{os.environ['PATH']}"}
        for cmd in ("uci", "cp", "ip", "wg", "id", "qrencode", "opkg", "ifup", "ifdown", "fw4", "modprobe", "curl", "wget", "logger", "logread", "ifstatus", "jsonfilter", "sleep"):
            path = self.root / "bin" / cmd
            path.write_text(OPENWRT_COMMAND)
            path.chmod(0o755)
        for service in ("network", "dnsmasq", "kmwan", "firewall"):
            path = self.root / "etc/init.d" / service
            path.write_text('''#!/bin/sh
printf '%s %s\n' "$0" "$*" >> "$SANDBOX/events"
case "$0:$1" in
 */kmwan:restart)
  test "${FAIL_KMWAN_RESTART:-0}" != 1 || exit 1
  test "${KMWAN_RESTART_EXIT:-0}" = 0 || exit "$KMWAN_RESTART_EXIT"
  if test "${KMWAN_IPV6_EXIT_QUIRK:-0}" = 1; then
   ipv6_enabled=$(uci -q get glipv6.globals.enabled)
   # Reproduce the vendor tail: an implicit exit preserves this false test.
   [ "$ipv6_enabled" = 1 ] && :
   exit
  fi
  ;;
esac
''')
            path.chmod(0o755)
        # Model the procd command boundary, not its own implementation.
        rc = self.root / "etc/rc.common"
        rc.write_text('''#!/bin/sh
printf 'service %s %s\n' "$1" "$2" >> "$SANDBOX/events"
case "$2" in
 enable) touch "$SANDBOX/service-enabled" ;;
 disable) rm -f "$SANDBOX/service-enabled" ;;
 enabled) test -f "$SANDBOX/service-enabled" ;;
 start) touch "$SANDBOX/service-running" ;;
 running) test -f "$SANDBOX/service-running" ;;
 stop)
  rm -f "$SANDBOX/service-running"
  . "$1"
  if command -v service_stopped >/dev/null 2>&1; then service_stopped; fi
  ;;
esac
''')
        rc.chmod(0o755)
        for file in ROUTER.glob("cellbridge-*.sh"):
            text = file.read_text()
            for prefix in ("/etc/", "/usr/sbin/", "/var/run/", "/proc/gl-kmwan/", "/proc/net/"):
                text = text.replace(prefix, f"{self.root}{prefix}")
            target = self.root / "input" / file.name
            target.write_text(text)
            target.chmod(0o755)

    def run_script(self, name, *args, success=True):
        result = subprocess.run(["sh", str(self.root / "input" / name), *args],
                                env=self.env, capture_output=True, text=True, timeout=20)
        if success:
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        else:
            self.assertNotEqual(result.returncode, 0)
        return result

    def setup_router(self):
        self.run_script("cellbridge-setup.sh", "--phone-public-key", KEY)

    def config(self, name):
        return json.loads((self.root / "etc/config" / name).read_text())

    def add_wireguard_interface(self, name, port):
        network = self.config("network")
        network[name] = {
            "_type": "interface",
            "proto": "wireguard",
            "listen_port": str(port),
        }
        (self.root / "etc/config/network").write_text(json.dumps(network))

    def add_udp_listener(self, port):
        proc = self.root / "proc/net"
        proc.mkdir(parents=True, exist_ok=True)
        (proc / "udp").write_text(
            "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n"
            f"   0: 00000000:{port:04X} 00000000:0000 07 00000000:00000000 00:00000000 00000000     0        0 0 1 0000000000000000 0\n"
        )

    def simulate_firmware_flash(self):
        # A flash keeps /etc/config and drops everything else CellBridge installed.
        for path in ("etc/cellbridge-installed", "etc/cellbridge-phones.conf",
                     "usr/sbin/cellbridge-failover", "etc/init.d/cellbridge-failover",
                     "service-enabled", "service-running"):
            (self.root / path).unlink()
        shutil.rmtree(self.root / "etc/cellbridge-backup")

    def owned_entries(self, name):
        return [section for section, fields in self.config(name).items()
                if fields.get("cellbridge_managed") == "1" or fields["_type"].startswith("wireguard_")]

    def test_setup_over_a_wiped_install_saves_a_baseline_without_cellbridge_entries(self):
        self.setup_router()
        self.simulate_firmware_flash()
        result = self.run_script("cellbridge-setup.sh", "--phone-public-key", KEY)
        self.assertIn("baseline", result.stderr + result.stdout)
        backup = self.root / "etc/cellbridge-backup"
        saved_network = json.loads((backup / "network").read_text())
        # Unmarked edits (setup changes wan's metric) cannot be told apart and stay.
        self.assertEqual(sorted(saved_network), sorted(json.loads(self.originals["network"])))
        self.assertEqual(
            [s for s, f in saved_network.items() if f.get("cellbridge_managed") == "1" or f["_type"].startswith("wireguard_")], [])
        saved_firewall = json.loads((backup / "firewall").read_text())
        self.assertEqual(
            [s for s, f in saved_firewall.items() if f.get("cellbridge_managed") == "1" or f.get("name") == "vpn"], [])
        self.assertFalse((backup / "preexisting-wg0").exists())
        # The live router keeps its phone, so a re-run is not a second phone.
        self.assertTrue(self.owned_entries("network"))

    def test_first_install_reports_no_reconstructed_baseline(self):
        result = self.run_script("cellbridge-setup.sh", "--phone-public-key", KEY)
        self.assertNotIn("baseline", result.stderr + result.stdout)

    def test_scripts_use_no_tr_character_classes(self):
        # BusyBox tr on OpenWrt takes '[:space:]' as the characters [ : s p a c e ],
        # which stripped those letters out of phone keys.
        for script in Path(__file__).resolve().parents[1].glob("*.sh"):
            for number, line in enumerate(script.read_text().splitlines(), 1):
                if "tr " in line and "[:" in line.split("tr ", 1)[1]:
                    self.fail(f"{script.name}:{number} uses a tr character class")

    def test_setup_refuses_port_used_by_another_wireguard_interface_before_changes(self):
        self.add_wireguard_interface("wgserver", 51820)
        self.add_udp_listener(51820)
        result = self.run_script("cellbridge-setup.sh", success=False)
        self.assertIn("wgserver", result.stderr)
        self.assertIn("--port", result.stderr)
        self.assertFalse((self.root / "etc/cellbridge-backup").exists())
        self.assertFalse((self.root / "service-running").exists())

    def test_setup_refuses_occupied_udp_port_without_named_wireguard_owner(self):
        self.add_udp_listener(51820)
        result = self.run_script("cellbridge-setup.sh", success=False)
        self.assertIn("UDP 51820", result.stderr)
        self.assertIn("--port", result.stderr)
        self.assertFalse((self.root / "etc/cellbridge-backup").exists())

    def test_explicit_free_port_updates_config_and_qr(self):
        self.add_wireguard_interface("wgserver", 51820)
        self.add_udp_listener(51820)
        self.run_script("cellbridge-setup.sh", "--phone-public-key", KEY, "--port", "51830")
        self.assertEqual(self.config("network")["wg0"]["listen_port"], "51830")
        self.assertEqual(self.qr_payload()["endpoint"], "192.0.2.1:51830")

    def test_rerun_reuses_the_existing_wg0_port_even_while_it_is_listening(self):
        self.add_wireguard_interface("wgserver", 51820)
        self.add_udp_listener(51820)
        self.run_script("cellbridge-setup.sh", "--phone-public-key", KEY, "--port", "51830")
        self.add_udp_listener(51830)
        self.run_script("cellbridge-setup.sh", "--phone-public-key", KEY)
        self.assertEqual(self.config("network")["wg0"]["listen_port"], "51830")
        self.assertEqual(self.qr_payload()["endpoint"], "192.0.2.1:51830")

    def test_setup_brings_up_an_addressed_but_down_interface(self):
        (self.root / "wg0-down").touch()
        self.run_script("cellbridge-setup.sh", "--phone-public-key", KEY)
        self.assertEqual((self.root / "wg0-ifup").read_text(), "wg0")

    def test_invalid_port_is_rejected_before_changes(self):
        result = self.run_script("cellbridge-setup.sh", "--port", "70000", success=False)
        self.assertIn("--port", result.stderr)
        self.assertFalse((self.root / "etc/cellbridge-backup").exists())

    def test_setup_preserves_first_backup_and_revert_restores_every_configuration(self):
        self.setup_router()
        self.assertTrue((self.root / "service-enabled").exists())
        for name, data in self.originals.items():
            backup = self.root / "etc/cellbridge-backup" / name
            self.assertEqual(backup.read_bytes(), data)
            self.assertEqual(backup.stat().st_mode & 0o077, 0)
        self.assertEqual(self.config("network")["wan"].get("disabled", "0"), "0")
        self.assertEqual(self.config("network")["tethering"]["metric"], "1")
        self.assertEqual(self.config("network")["wan"]["metric"], "2")
        self.assertEqual(self.config("kmwan")["global"]["enable"], "1")
        self.assertEqual(self.config("kmwan")["usb"]["metric"], "1")
        self.assertEqual(self.config("kmwan")["wired"]["metric"], "2")
        peers = [v for v in self.config("network").values() if v["_type"] == "wireguard_wg0"]
        self.assertEqual(len(peers), 1)
        self.assertEqual(peers[0]["route_allowed_ips"], "0")
        self.setup_router()
        for name, data in self.originals.items():
            self.assertEqual((self.root / "etc/cellbridge-backup" / name).read_bytes(), data)
        self.run_script("cellbridge-revert.sh")
        for name, data in self.originals.items():
            self.assertEqual((self.root / "etc/config" / name).read_bytes(), data)
        self.assertFalse((self.root / "service-enabled").exists())
        self.assertFalse((self.root / "etc/init.d/cellbridge-failover").exists())
        self.assertFalse((self.root / "usr/sbin/cellbridge-failover").exists())
        self.assertFalse((self.root / "etc/cellbridge-backup").exists())
        before = {n: (self.root / "etc/config" / n).read_bytes() for n in self.originals}
        self.run_script("cellbridge-revert.sh")
        self.assertEqual({n: (self.root / "etc/config" / n).read_bytes() for n in before}, before)

    def test_missing_companion_aborts_before_router_configuration_changes(self):
        (self.root / "input/cellbridge-failover.sh").unlink(missing_ok=True)
        self.run_script("cellbridge-setup.sh", "--phone-public-key", KEY, success=False)
        self.assertFalse((self.root / "etc/cellbridge-backup").exists())
        for name, data in self.originals.items():
            self.assertEqual((self.root / "etc/config" / name).read_bytes(), data)

    def test_foreign_routing_table_aborts_before_configuration_changes(self):
        self.env["ROUTE_CONFLICT"] = "1"
        self.run_script("cellbridge-setup.sh", "--phone-public-key", KEY, success=False)
        for name, data in self.originals.items():
            self.assertEqual((self.root / "etc/config" / name).read_bytes(), data)

    def test_lost_completed_backup_cannot_be_replaced_with_modified_configuration(self):
        self.setup_router()
        backup = self.root / "etc/cellbridge-backup"
        (backup / "network").unlink()
        self.run_script("cellbridge-setup.sh", "--phone-public-key", KEY, success=False)
        self.assertFalse((backup / "network").exists())
        self.assertTrue((backup / "snapshot-complete").exists())

    def test_missing_kmwan_backup_refuses_guessed_restore(self):
        self.setup_router()
        backup = self.root / "etc/cellbridge-backup"
        (backup / "kmwan").unlink()
        before = (self.root / "etc/config/network").read_bytes()
        self.run_script("cellbridge-revert.sh", success=False)
        self.assertEqual((self.root / "etc/config/network").read_bytes(), before)
        self.assertTrue((backup / "snapshot-complete").exists())
        self.assertTrue((self.root / "etc/init.d/cellbridge-failover").exists())

    def test_failed_service_restore_keeps_backups_for_retry(self):
        self.setup_router()
        self.env["FAIL_KMWAN_RESTART"] = "1"
        self.run_script("cellbridge-revert.sh", success=False)
        self.assertTrue((self.root / "etc/cellbridge-backup/network").exists())
        self.env.pop("FAIL_KMWAN_RESTART")
        self.run_script("cellbridge-revert.sh")
        self.assertFalse((self.root / "etc/cellbridge-backup").exists())

    def test_existing_managed_files_and_service_enabled_state_are_restored(self):
        worker = self.root / "usr/sbin/cellbridge-failover"
        init = self.root / "etc/init.d/cellbridge-failover"
        worker_data = b"#!/bin/sh\n# CellBridge-managed previous version\nexit 0\n"
        init_data = f"#!{self.root}/etc/rc.common\n# CellBridge-managed previous service\n".encode()
        worker.write_bytes(worker_data)
        init.write_bytes(init_data)
        worker.chmod(0o700)
        init.chmod(0o700)
        (self.root / "service-enabled").touch()
        self.setup_router()
        self.run_script("cellbridge-revert.sh")
        self.assertEqual(worker.read_bytes(), worker_data)
        self.assertEqual(init.read_bytes(), init_data)
        self.assertTrue((self.root / "service-enabled").exists())
        self.assertFalse((self.root / "service-running").exists())
        self.run_script("cellbridge-revert.sh")
        self.assertEqual(worker.read_bytes(), worker_data)
        self.assertEqual(init.read_bytes(), init_data)

    def test_failed_copy_cannot_leave_a_reusable_partial_snapshot(self):
        self.env["FAIL_BACKUP_COPY"] = "1"
        self.run_script("cellbridge-setup.sh", "--phone-public-key", KEY, success=False)
        backup = self.root / "etc/cellbridge-backup"
        self.assertFalse((backup / "network").exists())
        self.assertFalse((backup / "snapshot-complete").exists())
        for name, data in self.originals.items():
            self.assertEqual((self.root / "etc/config" / name).read_bytes(), data)
        self.env.pop("FAIL_BACKUP_COPY")
        # Incomplete new-format snapshots must be repaired explicitly, never
        # filled from potentially modified live files on a later invocation.
        self.run_script("cellbridge-setup.sh", "--phone-public-key", KEY, success=False)

    def test_incomplete_snapshot_does_not_authorize_removal_of_original_files(self):
        backup = self.root / "etc/cellbridge-backup"
        backup.mkdir()
        for name in ("network", "firewall", "dhcp"):
            (backup / name).write_bytes(self.originals[name])
        worker = self.root / "usr/sbin/cellbridge-failover"
        original = b"#!/bin/sh\n# CellBridge-managed original\nexit 0\n"
        worker.write_bytes(original)
        worker.chmod(0o700)
        self.run_script("cellbridge-revert.sh", success=False)
        self.assertEqual(worker.read_bytes(), original)
        self.assertTrue(backup.exists())

    def test_missing_snapshot_metadata_cannot_recapture_installed_monitor(self):
        self.setup_router()
        backup = self.root / "etc/cellbridge-backup"
        (backup / "managed-files-snapshot").unlink()
        self.run_script("cellbridge-setup.sh", "--phone-public-key", KEY, success=False)
        self.assertFalse((backup / "managed-files-snapshot").exists())

    def test_missing_installed_worker_does_not_block_revert(self):
        self.setup_router()
        (self.root / "usr/sbin/cellbridge-failover").unlink()
        self.run_script("cellbridge-revert.sh")
        self.assertFalse((self.root / "etc/init.d/cellbridge-failover").exists())
        for name, data in self.originals.items():
            self.assertEqual((self.root / "etc/config" / name).read_bytes(), data)

    def test_firewall_restore_failure_keeps_snapshot(self):
        self.setup_router()
        self.env["FAIL_FIREWALL_RELOAD"] = "1"
        self.run_script("cellbridge-revert.sh", success=False)
        self.assertTrue((self.root / "etc/cellbridge-backup/network").exists())

    def test_existing_monitor_does_not_authorize_foreign_table_cleanup(self):
        worker = self.root / "usr/sbin/cellbridge-failover"
        worker.write_text("#!/bin/sh\n# CellBridge-managed original\nexit 0\n")
        worker.chmod(0o700)
        self.env["ROUTE_CONFLICT"] = "1"
        self.run_script("cellbridge-setup.sh", "--phone-public-key", KEY, success=False)
        for name, data in self.originals.items():
            self.assertEqual((self.root / "etc/config" / name).read_bytes(), data)

    def test_failed_routing_inspection_does_not_allow_installation(self):
        self.env["ROUTE_INSPECTION_FAILURE"] = "1"
        self.run_script("cellbridge-setup.sh", "--phone-public-key", KEY, success=False)
        for name, data in self.originals.items():
            self.assertEqual((self.root / "etc/config" / name).read_bytes(), data)

    def test_disabled_but_running_original_service_is_restarted_without_enabling(self):
        worker = self.root / "usr/sbin/cellbridge-failover"
        init = self.root / "etc/init.d/cellbridge-failover"
        worker.write_text("#!/bin/sh\n# CellBridge-managed original\nexit 0\n")
        init.write_text(f"#!{self.root}/etc/rc.common\n# CellBridge-managed original\n")
        worker.chmod(0o700)
        init.chmod(0o700)
        (self.root / "service-running").touch()
        self.setup_router()
        self.run_script("cellbridge-revert.sh")
        self.assertFalse((self.root / "service-enabled").exists())
        self.assertTrue((self.root / "service-running").exists())

    def qr_payload(self):
        return json.loads((self.root / "qr-payload").read_text().removeprefix("CELLBRIDGE1:"))

    def test_default_setup_generates_phone_keys_once_and_revert_removes_them(self):
        result = self.run_script("cellbridge-setup.sh")
        payload = self.qr_payload()
        self.assertEqual(payload["phonePrivateKey"], PHONE_PRIVATE)
        self.assertEqual(payload["phonePublicKey"], PHONE_PUBLIC)
        peers = [v for v in self.config("network").values() if v["_type"] == "wireguard_wg0"]
        self.assertEqual(peers[0]["public_key"], PHONE_PUBLIC)
        self.assertEqual(peers[0]["cellbridge_phone_private_key"], PHONE_PRIVATE)
        self.assertNotEqual(self.config("network")["wg0"]["private_key"], PHONE_PRIVATE)
        self.assertEqual((self.root / "etc/config/network").stat().st_mode & 0o077, 0)
        self.assertNotIn(PHONE_PRIVATE, result.stdout + result.stderr)
        self.assertNotIn(PHONE_PRIVATE, (self.root / "events").read_text())
        self.run_script("cellbridge-setup.sh")
        self.assertEqual(self.qr_payload(), payload)
        self.assertEqual((self.root / "genkey-count").read_text(), "2")
        self.assertEqual((self.root / "etc/cellbridge-backup/network").read_bytes(), self.originals["network"])
        self.run_script("cellbridge-revert.sh")
        self.assertEqual((self.root / "etc/config/network").read_bytes(), self.originals["network"])

    def test_explicit_phone_public_key_keeps_phone_managed_key_flow(self):
        self.setup_router()
        self.assertNotIn("phonePrivateKey", self.qr_payload())
        self.assertEqual(self.qr_payload()["phonePublicKey"], KEY)
        peers = [v for v in self.config("network").values() if v["_type"] == "wireguard_wg0"]
        self.assertNotIn("cellbridge_phone_private_key", peers[0])

    def test_corrupt_stored_phone_key_aborts_instead_of_rotating_it(self):
        network = self.config("network")
        network["phone"] = {"_type": "wireguard_wg0", "public_key": PHONE_PUBLIC,
                            "cellbridge_phone_private_key": "invalid-secret"}
        path = self.root / "etc/config/network"
        path.write_text(json.dumps(network))
        before = path.read_bytes()
        result = self.run_script("cellbridge-setup.sh", success=False)
        self.assertEqual(path.read_bytes(), before)
        self.assertNotIn("invalid-secret", result.stdout + result.stderr)
        self.assertFalse((self.root / "genkey-count").exists())

    def test_stored_generated_pair_must_match_and_is_restored_from_backup(self):
        network = self.config("network")
        network["phone"] = {"_type": "wireguard_wg0", "public_key": KEY,
                            "cellbridge_phone_private_key": PHONE_PRIVATE}
        path = self.root / "etc/config/network"
        path.write_text(json.dumps(network))
        before = path.read_bytes()
        self.run_script("cellbridge-setup.sh", success=False)
        self.assertEqual(path.read_bytes(), before)

    def test_revert_preserves_original_generated_phone_key_metadata(self):
        network = self.config("network")
        network["phone"] = {"_type": "wireguard_wg0", "public_key": PHONE_PUBLIC,
                            "cellbridge_phone_private_key": PHONE_PRIVATE}
        path = self.root / "etc/config/network"
        path.write_text(json.dumps(network))
        original = path.read_bytes()
        self.run_script("cellbridge-setup.sh")
        self.assertEqual(self.qr_payload()["phonePrivateKey"], PHONE_PRIVATE)
        self.run_script("cellbridge-revert.sh")
        self.assertEqual(path.read_bytes(), original)

    def test_switching_generated_keys_to_manual_mode_removes_private_qr_metadata(self):
        self.run_script("cellbridge-setup.sh")
        self.setup_router()
        self.assertNotIn("phonePrivateKey", self.qr_payload())
        self.assertEqual(self.qr_payload()["phonePublicKey"], KEY)
        peers = [v for v in self.config("network").values() if v["_type"] == "wireguard_wg0"]
        self.assertNotIn("cellbridge_phone_private_key", peers[0])
        self.assertEqual((self.root / "genkey-count").read_text(), "2")

    def test_failed_qr_renderer_prints_matching_raw_payload_without_argv_leaks(self):
        self.env["FAIL_QR_RENDER"] = "1"
        result = self.run_script("cellbridge-setup.sh")
        raw = next(line for line in result.stdout.splitlines() if line.startswith("CELLBRIDGE1:"))
        payload = json.loads(raw.removeprefix("CELLBRIDGE1:"))
        self.assertEqual(payload["phonePrivateKey"], PHONE_PRIVATE)
        self.assertEqual(payload["phonePublicKey"], PHONE_PUBLIC)
        self.assertNotIn(PHONE_PRIVATE, result.stderr)
        self.assertNotIn(PHONE_PRIVATE, (self.root / "events").read_text())

    def configure_native_restart_quirk(self, *, runtime="wan:online\n", up="wan"):
        (self.root / "etc/config/glipv6").write_text(json.dumps({
            "globals": {"_type": "globals", "enabled": "0"},
        }))
        proc = self.root / "proc/gl-kmwan"
        proc.mkdir(parents=True)
        (proc / "config").write_text(runtime)
        self.env["KMWAN_IPV6_EXIT_QUIRK"] = "1"
        self.env["KMWAN_UP_INTERFACES"] = up

    def test_vendor_ipv6_exit_quirk_allows_setup_and_exact_revert_when_runtime_ready(self):
        self.configure_native_restart_quirk()
        self.setup_router()
        self.assertTrue((self.root / "service-running").exists())
        self.assertEqual(self.qr_payload()["phonePublicKey"], KEY)
        self.run_script("cellbridge-revert.sh")
        for name, data in self.originals.items():
            self.assertEqual((self.root / "etc/config" / name).read_bytes(), data)
        self.assertFalse((self.root / "etc/cellbridge-backup").exists())

    def test_exit_quirk_allows_disconnected_backups_without_claiming_internet(self):
        self.configure_native_restart_quirk(runtime="", up="")
        self.setup_router()
        self.assertTrue((self.root / "service-running").exists())

    def test_exit_quirk_does_not_mask_missing_up_interface_registration(self):
        self.configure_native_restart_quirk(runtime="tethering:online\n", up="wan")
        self.run_script("cellbridge-setup.sh", "--phone-public-key", KEY, success=False)
        self.assertFalse((self.root / "qr-payload").exists())
        self.assertFalse((self.root / "service-running").exists())
        self.assertTrue((self.root / "etc/cellbridge-backup/network").exists())

    def test_exit_quirk_does_not_mask_unavailable_native_engine(self):
        self.configure_native_restart_quirk()
        (self.root / "proc/gl-kmwan/config").unlink()
        self.run_script("cellbridge-setup.sh", "--phone-public-key", KEY, success=False)
        self.assertFalse((self.root / "service-running").exists())

    def test_non_quirk_exit_code_is_fatal_even_with_ready_runtime(self):
        self.configure_native_restart_quirk()
        self.env["KMWAN_RESTART_EXIT"] = "2"
        self.run_script("cellbridge-setup.sh", "--phone-public-key", KEY, success=False)
        self.assertFalse((self.root / "service-running").exists())

    def test_exit_quirk_does_not_mask_failed_status_inspection_of_configured_interfaces(self):
        self.configure_native_restart_quirk()
        self.env["FAIL_IFSTATUS"] = "1"
        self.run_script("cellbridge-setup.sh", "--phone-public-key", KEY, success=False)
        self.assertFalse((self.root / "service-running").exists())

    def test_retry_after_native_restart_failure_reuses_keys_and_original_snapshot(self):
        self.env["FAIL_KMWAN_RESTART"] = "1"
        self.run_script("cellbridge-setup.sh", success=False)
        peers = [v for v in self.config("network").values() if v["_type"] == "wireguard_wg0"]
        original_phone_key = peers[0]["cellbridge_phone_private_key"]
        self.assertFalse((self.root / "qr-payload").exists())
        self.env.pop("FAIL_KMWAN_RESTART")
        self.configure_native_restart_quirk()
        self.run_script("cellbridge-setup.sh")
        self.assertEqual(self.qr_payload()["phonePrivateKey"], original_phone_key)
        self.assertEqual((self.root / "genkey-count").read_text(), "2")
        self.assertEqual((self.root / "etc/cellbridge-backup/network").read_bytes(), self.originals["network"])

    def test_revert_keeps_original_snapshot_if_quirk_runtime_validation_fails(self):
        self.setup_router()
        self.configure_native_restart_quirk(runtime="", up="wan")
        self.run_script("cellbridge-revert.sh", success=False)
        self.assertTrue((self.root / "etc/cellbridge-backup/network").exists())

    def phones(self):
        return (self.root / "etc/cellbridge-phones.conf").read_text()

    def test_add_phone_has_independent_credentials_without_touching_main(self):
        self.run_script("cellbridge-setup.sh", "--label", "main")
        first_qr = self.qr_payload()
        first = self.config("network")
        self.run_script("cellbridge-setup.sh", "--add-phone", "--label", "backup")
        after = self.config("network")
        for name, fields in first.items():
            self.assertEqual(after[name], fields, name)
        self.assertEqual(after["wg1"]["addresses"], ["10.10.11.1/24"])
        self.assertEqual(after["wg1"]["cellbridge_managed"], "1")
        second_qr = self.qr_payload()
        self.assertEqual(second_qr["address"], "10.10.11.2/24")
        self.assertEqual(second_qr["endpoint"], "192.0.2.1:51830")
        self.assertNotEqual(first_qr["phonePrivateKey"], second_qr["phonePrivateKey"])
        peer = next(v for v in after.values() if v["_type"] == "wireguard_wg1")
        self.assertEqual(peer["persistent_keepalive"], "25")
        self.assertEqual(self.phones(), "wg0 10.10.10.1 51820 51821 10 main\nwg1 10.10.11.1 51830 51831 20 backup\n")
        self.assertEqual((self.root / "etc/cellbridge-phones.conf").stat().st_mode & 0o077, 0)
        self.run_script("cellbridge-setup.sh", "--phone", "wg1")
        self.assertEqual(self.qr_payload(), second_qr)

    def test_priority_label_update_preserves_keys_and_other_configuration(self):
        self.run_script("cellbridge-setup.sh")
        before = {name: (self.root / "etc/config" / name).read_bytes() for name in self.originals}
        self.run_script("cellbridge-setup.sh", "--priority", "7", "--label", "unlimited")
        self.assertEqual(self.phones(), "wg0 10.10.10.1 51820 51821 7 unlimited\n")
        for name, content in before.items():
            self.assertEqual((self.root / "etc/config" / name).read_bytes(), content)
        self.run_script("cellbridge-setup.sh")
        self.assertEqual(self.phones(), "wg0 10.10.10.1 51820 51821 7 unlimited\n")

    def test_list_phones_is_read_only_without_snapshot(self):
        result = self.run_script("cellbridge-setup.sh", "--list-phones")
        self.assertNotIn("wg0", result.stdout)
        self.assertFalse((self.root / "etc/cellbridge-backup").exists())
        self.assertFalse((self.root / "genkey-count").exists())

    def test_add_phone_collision_stops_before_configuration_changes(self):
        self.run_script("cellbridge-setup.sh", "--port", "51830")
        before = (self.root / "etc/config/network").read_bytes()
        self.run_script("cellbridge-setup.sh", "--add-phone", success=False)
        self.assertEqual((self.root / "etc/config/network").read_bytes(), before)
        self.run_script("cellbridge-setup.sh", "--add-phone", "--port", "51840", "--phone-public-key", KEY)
        self.assertEqual(self.qr_payload()["endpoint"], "192.0.2.1:51840")
        self.assertNotIn("phonePrivateKey", self.qr_payload())

    def test_failed_add_phone_leaves_no_half_made_phone_and_a_retry_succeeds(self):
        self.setup_router()
        before = self.config("network")
        self.env["FAIL_FIREWALL_COMMIT"] = "1"
        self.run_script("cellbridge-setup.sh", "--add-phone", "--phone-public-key", KEY2, success=False)
        self.env.pop("FAIL_FIREWALL_COMMIT")
        network = self.config("network")
        self.assertEqual(sorted(k for k in network if k.startswith("wg") or k.startswith("@")), sorted(k for k in before if k.startswith("wg") or k.startswith("@")),
                         "the failed run removed the interface and peer it had started to create")
        self.assertNotIn("wg1", network)
        self.assertNotIn("wg1", self.config("firewall").get("cellbridge_vpn", {}).get("network", []))
        self.run_script("cellbridge-setup.sh", "--add-phone", "--phone-public-key", KEY2)
        self.assertEqual(self.config("network")["wg1"]["proto"], "wireguard")

    def test_a_phone_that_finished_registering_is_kept_when_a_later_step_fails(self):
        self.setup_router()
        (self.root / "wg1-down").touch()  # the new tunnel never comes up, after the phone is registered
        self.run_script("cellbridge-setup.sh", "--add-phone", "--phone-public-key", KEY2, success=False)
        (self.root / "wg1-down").unlink()
        self.assertIn("wg1", self.config("network"), "a registered phone is never rolled back; retry reuses it")
        self.run_script("cellbridge-setup.sh", "--add-phone", "--phone-public-key", KEY2)

    # --- app-driven phone management (cellbridge-provision.sh) ---

    def leave_stale_slot(self, name="wg1", **extra):
        network = self.config("network")
        network[name] = {"_type": "interface", "private_key": "x" * 43 + "=", **extra}
        (self.root / "etc/config/network").write_text(json.dumps(network))

    def listed(self, *args):
        out = self.run_script("cellbridge-provision.sh", "list-phones", *args).stdout
        return json.loads(next(l for l in out.splitlines() if l.startswith("CELLBRIDGE-PHONES:")).removeprefix("CELLBRIDGE-PHONES:"))

    def test_register_stores_the_phone_name_and_the_list_shows_it(self):
        self.run_script("cellbridge-provision.sh", "register", PHONE_PUBLIC, "5", "-", "Pixel-8")
        self.assertEqual(self.listed()["phones"][0]["label"], "Pixel-8")

    def test_register_refuses_a_name_the_router_cannot_store(self):
        self.run_script("cellbridge-provision.sh", "register", PHONE_PUBLIC, "5", "-", "bad name!", success=False)

    def test_an_unfinished_slot_is_listed_as_stale_but_a_foreign_interface_is_not(self):
        self.run_script("cellbridge-provision.sh", "register", PHONE_PUBLIC, "5")
        self.leave_stale_slot("wg1")
        self.add_wireguard_interface("wg2", 51900)  # someone's own tunnel: proto and port set
        self.assertEqual(self.listed()["stale"], ["wg1"])

    def test_repair_removes_only_an_unfinished_slot_and_a_phone_can_then_be_added(self):
        self.run_script("cellbridge-provision.sh", "register", PHONE_PUBLIC, "5")
        self.leave_stale_slot("wg1")
        self.run_script("cellbridge-provision.sh", "repair", "wg1")
        self.assertNotIn("wg1", self.config("network"))
        self.assertIn("wg0", self.config("network"))
        self.run_script("cellbridge-provision.sh", "register", KEY2, "6")
        self.assertEqual(self.config("network")["wg1"]["proto"], "wireguard")

    def test_repair_refuses_a_registered_phone_a_foreign_interface_and_a_missing_slot(self):
        self.run_script("cellbridge-provision.sh", "register", PHONE_PUBLIC, "5")
        self.add_wireguard_interface("wg2", 51900)
        before = (self.root / "etc/config/network").read_bytes()
        for slot in ("wg0", "wg2", "wg5"):
            self.run_script("cellbridge-provision.sh", "repair", slot, success=False)
        self.run_script("cellbridge-provision.sh", "repair", "eth0", success=False)
        self.assertEqual((self.root / "etc/config/network").read_bytes(), before)

    def test_set_phone_changes_priority_and_name_and_refuses_a_taken_priority(self):
        self.run_script("cellbridge-provision.sh", "register", PHONE_PUBLIC, "5")
        self.run_script("cellbridge-provision.sh", "register", KEY2, "7")
        self.run_script("cellbridge-provision.sh", "set-phone", "wg1", "2", "Tablet")
        phones = {p["interface"]: p for p in self.listed()["phones"]}
        self.assertEqual((phones["wg1"]["priority"], phones["wg1"]["label"]), (2, "Tablet"))
        self.assertEqual(phones["wg0"]["priority"], 5)
        self.run_script("cellbridge-provision.sh", "set-phone", "wg1", "5", success=False)
        self.run_script("cellbridge-provision.sh", "set-phone", "wg1", "11", success=False)
        self.run_script("cellbridge-provision.sh", "set-phone", "wg6", "3", success=False)

    def test_reorder_makes_list_order_the_priority_and_keeps_names(self):
        self.run_script("cellbridge-provision.sh", "register", PHONE_PUBLIC, "5", "-", "First")
        self.run_script("cellbridge-provision.sh", "register", KEY2, "7", "-", "Second")
        self.run_script("cellbridge-provision.sh", "register", "C" * 43 + "=", "9", "-", "Third")
        self.run_script("cellbridge-provision.sh", "reorder", "wg2", "wg0", "wg1")
        phones = {p["interface"]: (p["priority"], p["label"]) for p in self.listed()["phones"]}
        self.assertEqual(phones, {"wg2": (1, "Third"), "wg0": (2, "First"), "wg1": (3, "Second")})

    def test_reorder_refuses_a_list_that_is_not_every_phone_exactly_once(self):
        self.run_script("cellbridge-provision.sh", "register", PHONE_PUBLIC, "5")
        self.run_script("cellbridge-provision.sh", "register", KEY2, "7")
        before = (self.root / "etc/cellbridge-phones.conf").read_bytes()
        for bad in (["wg0"], ["wg0", "wg0"], ["wg0", "wg1", "wg2"], ["wg0", "eth0"], []):
            self.run_script("cellbridge-provision.sh", "reorder", *bad, success=False)
        self.assertEqual((self.root / "etc/cellbridge-phones.conf").read_bytes(), before)

    def test_unmarked_existing_interface_cannot_be_adopted(self):
        self.add_wireguard_interface("wg1", 51900)
        before = (self.root / "etc/config/network").read_bytes()
        self.run_script("cellbridge-setup.sh", "--phone", "wg1", success=False)
        self.run_script("cellbridge-setup.sh", "--add-phone", success=False)
        self.assertEqual((self.root / "etc/config/network").read_bytes(), before)

    def test_manual_legacy_upgrade_preserves_existing_phone_key_without_option(self):
        self.setup_router()
        network = self.config("network")
        network["wg0"].pop("cellbridge_managed", None)
        (self.root / "etc/config/network").write_text(json.dumps(network))
        (self.root / "etc/cellbridge-phones.conf").unlink(missing_ok=True)
        self.run_script("cellbridge-setup.sh")
        self.assertEqual(self.qr_payload()["phonePublicKey"], KEY)
        self.assertNotIn("phonePrivateKey", self.qr_payload())
        self.assertEqual(self.config("network")["wg0"]["cellbridge_managed"], "1")

    def test_phone_file_mismatch_does_not_repair_by_rotating_keys(self):
        self.run_script("cellbridge-setup.sh")
        file = self.root / "etc/cellbridge-phones.conf"
        file.write_text(self.phones().replace("51820", "51840"))
        before = (self.root / "etc/config/network").read_bytes()
        self.run_script("cellbridge-setup.sh", success=False)
        self.assertEqual((self.root / "etc/config/network").read_bytes(), before)

    def test_two_phone_revert_restores_originals_and_removes_inventory(self):
        self.run_script("cellbridge-setup.sh")
        self.run_script("cellbridge-setup.sh", "--add-phone")
        self.run_script("cellbridge-revert.sh")
        for name, content in self.originals.items():
            self.assertEqual((self.root / "etc/config" / name).read_bytes(), content)
        self.assertFalse((self.root / "etc/cellbridge-phones.conf").exists())
        self.run_script("cellbridge-revert.sh")

    def test_no_snapshot_cleanup_preserves_foreign_tunnel_and_shared_firewall(self):
        self.add_wireguard_interface("wg2", 51900)
        network = self.config("network")
        network["wg2"]["addresses"] = ["10.10.12.1/24"]
        (self.root / "etc/config/network").write_text(json.dumps(network))
        firewall = self.config("firewall")
        firewall["user_vpn"] = {"_type": "zone", "name": "vpn", "network": ["wg2"]}
        firewall["user_fwd"] = {"_type": "forwarding", "src": "lan", "dest": "vpn"}
        (self.root / "etc/config/firewall").write_text(json.dumps(firewall))
        self.run_script("cellbridge-setup.sh")
        # Add-phone intentionally refuses any stale wgN; create a second owned
        # partial-install fixture directly to exercise recovery without adoption.
        network = self.config("network")
        network["wg1"] = {"_type": "interface", "proto": "wireguard", "cellbridge_managed": "1",
                          "listen_port": "51830", "addresses": ["10.10.11.1/24"]}
        network["phone1"] = {"_type": "wireguard_wg1", "public_key": KEY}
        (self.root / "etc/config/network").write_text(json.dumps(network))
        shutil.rmtree(self.root / "etc/cellbridge-backup")
        self.run_script("cellbridge-revert.sh")
        after = self.config("network")
        self.assertNotIn("wg0", after)
        self.assertNotIn("wg1", after)
        self.assertNotIn("phone1", after)
        self.assertEqual(after["wg2"], network["wg2"])
        self.assertEqual(self.config("firewall")["user_vpn"]["network"], ["wg2"])
        self.assertEqual(self.config("firewall")["user_fwd"], firewall["user_fwd"])
        self.assertFalse((self.root / "etc/cellbridge-phones.conf").exists())
        before = (self.root / "etc/config/network").read_bytes()
        self.run_script("cellbridge-revert.sh")
        self.assertEqual((self.root / "etc/config/network").read_bytes(), before)

    def test_no_snapshot_custom_port_manual_legacy_cleanup_requires_provenance(self):
        self.run_script("cellbridge-setup.sh", "--phone-public-key", KEY, "--port", "51900")
        network = self.config("network")
        network["wg0"].pop("cellbridge_managed")
        (self.root / "etc/config/network").write_text(json.dumps(network))
        shutil.rmtree(self.root / "etc/cellbridge-backup")
        self.run_script("cellbridge-revert.sh")
        self.assertNotIn("wg0", self.config("network"))

    def test_monitor_file_does_not_authorize_deleting_unmarked_wg0(self):
        self.add_wireguard_interface("wg0", 51820)
        network = self.config("network")
        network["wg0"]["addresses"] = ["10.10.10.1/24"]
        (self.root / "etc/config/network").write_text(json.dumps(network))
        worker = self.root / "usr/sbin/cellbridge-failover"
        worker.write_text("#!/bin/sh\n# CellBridge-managed old worker\nexit 0\n")
        worker.chmod(0o700)
        self.run_script("cellbridge-revert.sh")
        self.assertEqual(self.config("network"), network)

    def test_documented_label_command_completes_legacy_migration(self):
        self.setup_router()
        network = self.config("network")
        network["wg0"].pop("cellbridge_managed")
        for fields in network.values():
            if fields["_type"] == "wireguard_wg0":
                fields.pop("persistent_keepalive")
        (self.root / "etc/config/network").write_text(json.dumps(network))
        (self.root / "etc/cellbridge-phones.conf").unlink()
        worker = self.root / "usr/sbin/cellbridge-failover"
        worker.write_text("#!/bin/sh\n# CellBridge-managed legacy\nexit 0\n")
        self.run_script("cellbridge-setup.sh", "--label", "main")
        self.assertEqual(worker.read_bytes(), (self.root / "input/cellbridge-failover.sh").read_bytes())
        self.assertEqual(self.config("network")["wg0"]["cellbridge_managed"], "1")
        peer = next(v for v in self.config("network").values() if v["_type"] == "wireguard_wg0")
        self.assertEqual(peer["persistent_keepalive"], "25")
        self.assertEqual(peer["public_key"], KEY)
        self.assertEqual(self.phones(), "wg0 10.10.10.1 51820 51821 10 main\n")

    def test_fresh_busybox_install_obtains_ip_full_before_numeric_route_inspection(self):
        self.env["IP_FULL_MISSING"] = "1"
        self.setup_router()
        self.assertTrue((self.root / "ip-full-installed").exists())
        self.assertIn("wg0", self.config("network"))

    def check_no_snapshot_retry(self, failure):
        self.setup_router()
        shutil.rmtree(self.root / "etc/cellbridge-backup")
        self.env[failure] = "1"
        self.run_script("cellbridge-revert.sh", success=False)
        self.assertNotIn("wg0", self.config("network"))
        self.env.pop(failure)
        self.run_script("cellbridge-revert.sh")
        self.assertNotIn("cellbridge_vpn", self.config("firewall"))
        self.assertNotIn("cellbridge_fwd", self.config("firewall"))
        self.assertFalse((self.root / "etc/cellbridge-installed").exists())
        self.assertFalse((self.root / "etc/cellbridge-cleanup").exists())

    def test_no_snapshot_retry_retains_proven_inventory_after_firewall_failure(self):
        self.check_no_snapshot_retry("FAIL_FIREWALL_MEMBERSHIP")

    def test_no_snapshot_retry_retains_proven_inventory_after_reload_failure(self):
        self.check_no_snapshot_retry("FAIL_FIREWALL_RELOAD")

    def test_lost_inventory_snapshot_metadata_cannot_be_recaptured(self):
        self.setup_router()
        backup = self.root / "etc/cellbridge-backup"
        (backup / "phones-file-snapshot").unlink()
        before = (self.root / "etc/config/network").read_bytes()
        self.run_script("cellbridge-setup.sh", success=False)
        self.assertFalse((backup / "phones-file-snapshot").exists())
        self.run_script("cellbridge-revert.sh", success=False)
        self.assertEqual((self.root / "etc/config/network").read_bytes(), before)

    def test_version_two_snapshot_can_upgrade_once_without_recapturing_originals(self):
        self.setup_router()
        backup = self.root / "etc/cellbridge-backup"
        (backup / "snapshot-version").write_text("2\n")
        (backup / "phones-file-snapshot").unlink()
        (self.root / "etc/cellbridge-phones.conf").unlink()
        self.setup_router()
        self.assertEqual((backup / "snapshot-version").read_text(), "3\n")
        self.run_script("cellbridge-revert.sh")
        self.assertFalse((self.root / "etc/cellbridge-phones.conf").exists())

    def test_provision_internet_check_reports_offline_without_mutations(self):
        self.env["NET_OFFLINE"] = "1"
        # Offline with a package to download: wait.
        (self.root / "etc/ssl/certs/ca-certificates.crt").unlink()
        result = self.run_script("cellbridge-provision.sh", "check-internet", success=False)
        self.assertEqual(result.returncode, 75)
        self.assertFalse((self.root / "etc/cellbridge-backup").exists())
        self.env.pop("NET_OFFLINE")
        self.run_script("cellbridge-provision.sh", "check-internet")

    def test_provision_registers_offline_when_nothing_needs_downloading(self):
        # The phone being set up may be the router's only uplink.
        self.env["NET_OFFLINE"] = "1"
        result = self.run_script("cellbridge-provision.sh", "check-internet")
        self.assertIn("setup has everything it needs", result.stderr)
        result = self.run_script("cellbridge-provision.sh", "register", KEY, "1")
        self.assertEqual(self.phones(), "wg0 10.10.10.1 51820 51821 1 -\n")
        self.assertTrue(any(line.startswith("CELLBRIDGE1:") for line in result.stdout.splitlines()))

    def test_provision_register_is_idempotent_for_the_same_public_key(self):
        self.run_script("cellbridge-provision.sh", "register", KEY, "5")
        self.assertEqual(self.phones(), "wg0 10.10.10.1 51820 51821 5 -\n")
        peers = [v for v in self.config("network").values() if v["_type"] == "wireguard_wg0"]
        self.assertEqual(peers[0]["public_key"], KEY)
        self.assertEqual(peers[0]["preshared_key"], "A" * 43 + "=")
        before = self.config("network")["wg0"]
        result = self.run_script("cellbridge-provision.sh", "register", KEY, "5")
        self.assertEqual(self.phones(), "wg0 10.10.10.1 51820 51821 5 -\n")
        self.assertEqual(self.config("network")["wg0"], before)
        # Only the router private key is ever generated; re-registration must
        # not rotate the phone peer or generate extra keys.
        self.assertEqual((self.root / "genkey-count").read_text(), "1")
        payload = json.loads(
            next(line for line in result.stdout.splitlines() if line.startswith("CELLBRIDGE1:"))
            .removeprefix("CELLBRIDGE1:")
        )
        self.assertEqual(payload["phonePublicKey"], KEY)

    def test_provision_register_rejects_occupied_priority_and_bad_range(self):
        self.run_script("cellbridge-provision.sh", "register", KEY, "5")
        before = (self.root / "etc/config/network").read_bytes()
        other = "B" * 43 + "="
        self.run_script("cellbridge-provision.sh", "register", other, "5", success=False)
        self.assertEqual((self.root / "etc/config/network").read_bytes(), before)
        for priority in ("0", "11", "x"):
            self.run_script("cellbridge-provision.sh", "register", other, priority, success=False)

    def provisioned_peers(self, interface="wg0"):
        return [v for v in self.config("network").values() if v["_type"] == f"wireguard_{interface}"]

    def test_provision_lists_phones_without_secrets(self):
        self.run_script("cellbridge-provision.sh", "register", PHONE_PUBLIC, "5")
        self.env["HANDSHAKE_EPOCH"] = str(int(time.time()) - 120)
        result = self.run_script("cellbridge-provision.sh", "list-phones")
        lines = [line for line in result.stdout.splitlines() if line.startswith("CELLBRIDGE-PHONES:")]
        self.assertEqual(len(lines), 1, result.stdout)
        phones = json.loads(lines[0].removeprefix("CELLBRIDGE-PHONES:"))["phones"]
        self.assertEqual(len(phones), 1)
        age = phones[0].pop("handshakeAgeSeconds")
        self.assertTrue(110 <= age <= 140, age)
        self.assertEqual(phones, [{"interface": "wg0", "priority": 5, "label": "", "current": False}])
        for secret in (PHONE_PUBLIC, "A" * 43 + "=", "PrivateKey"):
            self.assertNotIn(secret, result.stdout + result.stderr)

    def test_provision_list_marks_the_phone_that_is_already_registered(self):
        self.run_script("cellbridge-provision.sh", "register", PHONE_PUBLIC, "5")
        self.run_script("cellbridge-provision.sh", "register", "B" * 43 + "=", "7")
        result = self.run_script("cellbridge-provision.sh", "list-phones", "B" * 43 + "=")
        line = next(l for l in result.stdout.splitlines() if l.startswith("CELLBRIDGE-PHONES:"))
        phones = json.loads(line.removeprefix("CELLBRIDGE-PHONES:"))["phones"]
        self.assertEqual([(p["interface"], p["current"]) for p in phones], [("wg0", False), ("wg1", True)])
        self.run_script("cellbridge-provision.sh", "list-phones", "not a key", success=False)

    def test_provision_lists_nothing_on_an_unconfigured_router(self):
        result = self.run_script("cellbridge-provision.sh", "list-phones")
        self.assertIn('CELLBRIDGE-PHONES:{"phones":[],"stale":[]}', result.stdout)
        self.assertFalse((self.root / "etc/cellbridge-backup").exists())

    def test_register_replace_reuses_the_slot_and_rotates_the_preshared_key(self):
        self.run_script("cellbridge-provision.sh", "register", PHONE_PUBLIC, "5")
        old_psk = self.provisioned_peers()[0]["preshared_key"]
        result = self.run_script("cellbridge-provision.sh", "register", KEY, "5", "wg0")
        self.assertEqual(self.phones(), "wg0 10.10.10.1 51820 51821 5 -\n")
        self.assertNotIn("wg1", self.config("network"))
        peers = self.provisioned_peers()
        self.assertEqual([p["public_key"] for p in peers], [KEY])
        self.assertNotEqual(peers[0]["preshared_key"], old_psk)
        payload = json.loads(next(l for l in result.stdout.splitlines() if l.startswith("CELLBRIDGE1:")).removeprefix("CELLBRIDGE1:"))
        self.assertEqual((payload["phonePublicKey"], payload["address"]), (KEY, "10.10.10.2/24"))

    def test_register_replace_retry_is_idempotent(self):
        self.run_script("cellbridge-provision.sh", "register", PHONE_PUBLIC, "5")
        self.run_script("cellbridge-provision.sh", "register", KEY, "5", "wg0")
        psk = self.provisioned_peers()[0]["preshared_key"]
        self.run_script("cellbridge-provision.sh", "register", KEY, "5", "wg0")
        self.assertEqual(self.provisioned_peers()[0]["preshared_key"], psk)
        self.assertEqual(len(self.provisioned_peers()), 1)

    def test_register_replace_refuses_unknown_or_malformed_targets(self):
        self.run_script("cellbridge-provision.sh", "register", PHONE_PUBLIC, "5")
        before = (self.root / "etc/config/network").read_bytes()
        for target in ("wg3", "wg9", "eth0", "wg0;x"):
            with self.subTest(target=target):
                self.run_script("cellbridge-provision.sh", "register", KEY, "6", target, success=False)
                self.assertEqual((self.root / "etc/config/network").read_bytes(), before)

    def test_register_replace_keeps_priority_uniqueness_between_other_phones(self):
        self.run_script("cellbridge-provision.sh", "register", PHONE_PUBLIC, "5")
        self.run_script("cellbridge-provision.sh", "register", "B" * 43 + "=", "7")
        before = (self.root / "etc/config/network").read_bytes()
        self.run_script("cellbridge-provision.sh", "register", KEY, "5", "wg1", success=False)
        self.assertEqual((self.root / "etc/config/network").read_bytes(), before)
        self.run_script("cellbridge-provision.sh", "register", KEY, "7", "wg1")
        self.assertEqual([p["public_key"] for p in self.provisioned_peers("wg1")], [KEY])

    def write_feeds(self, text):
        (self.root / "etc/opkg").mkdir(exist_ok=True)
        (self.root / "etc/opkg.conf").write_text("dest root /\noption overlay_root /overlay\n")
        (self.root / "etc/opkg/distfeeds.conf").write_text(text)

    def test_provision_lists_the_hosts_of_the_https_package_feeds(self):
        self.write_feeds(
            "src/gz core https://feeds.example.net/releases/core\n"
            "src/gz pub https://feeds.example.net/releases/pub\n"
            "# src/gz off https://commented.example.net/x\n"
            "src/gz plain http://insecure.example.net/x\n"
            "src/gz odd https://bad_host.example.net/x\n"
            "src/gz ported https://ported.example.net:8443/x\n"
            "src local https://Other.Example.ORG/packages\n")
        result = self.run_script("cellbridge-provision.sh", "feeds")
        self.assertEqual(result.stdout.strip(), 'CELLBRIDGE-FEEDS:["feeds.example.net","other.example.org"]')

    def test_provision_lists_no_feeds_when_there_are_none(self):
        result = self.run_script("cellbridge-provision.sh", "feeds")
        self.assertEqual(result.stdout.strip(), "CELLBRIDGE-FEEDS:[]")

    def test_proxy_lets_an_offline_router_with_missing_packages_proceed(self):
        self.env["NET_OFFLINE"] = "1"
        (self.root / "etc/ssl/certs/ca-certificates.crt").unlink()
        self.run_script("cellbridge-provision.sh", "check-internet", success=False)
        self.env["CELLBRIDGE_PROXY"] = "http://127.0.0.1:18123"
        result = self.run_script("cellbridge-provision.sh", "check-internet")
        self.assertIn("phone", result.stderr)

    def test_register_downloads_packages_through_the_proxy_only_for_opkg(self):
        self.env.update({"NET_OFFLINE": "1", "IP_FULL_MISSING": "1", "CELLBRIDGE_PROXY": "http://127.0.0.1:18123"})
        self.run_script("cellbridge-provision.sh", "register", KEY, "1")
        self.assertEqual((self.root / "opkg-proxy").read_text(), "http://127.0.0.1:18123")
        events = (self.root / "events").read_text()
        self.assertIn("opkg update", events)
        self.assertIn("opkg install", events)
        self.assertEqual(self.phones(), "wg0 10.10.10.1 51820 51821 1 -\n")

    def test_register_without_a_proxy_never_sets_one_for_opkg(self):
        self.env["IP_FULL_MISSING"] = "1"
        self.run_script("cellbridge-provision.sh", "register", KEY, "1")
        self.assertFalse((self.root / "opkg-proxy").exists())

    def test_app_output_stdout_is_only_the_machine_payload(self):
        result = self.run_script("cellbridge-setup.sh", "--register", "--app-output",
                                 "--phone-public-key", PHONE_PUBLIC, "--priority", "3")
        lines = [line for line in result.stdout.splitlines() if line.strip()]
        self.assertEqual(len(lines), 1, result.stdout)
        self.assertTrue(lines[0].startswith("CELLBRIDGE1:"), lines[0])
        payload = json.loads(lines[0].removeprefix("CELLBRIDGE1:"))
        self.assertEqual(payload["phonePublicKey"], PHONE_PUBLIC)
        self.assertEqual(payload["address"], "10.10.10.2/24")
        self.assertNotIn("phonePrivateKey", payload)
        self.assertNotIn("PrivateKey", result.stdout)
        self.assertNotIn("PresharedKey", result.stdout)
        self.assertNotIn("PresharedKey", result.stderr)
        self.assertNotIn(payload["presharedKey"], result.stderr)
        self.assertIn("Configuring network.wg0", result.stderr)
        self.assertEqual(self.config("kmwan")["usb"]["metric"], "1")
        self.assertEqual(self.config("dhcp")["dns"]["server"], ["1.1.1.1"])

    def test_explicit_dns_is_global_when_adding_backup(self):
        self.run_script("cellbridge-setup.sh")
        main = self.config("network")["wg0"]
        self.run_script("cellbridge-setup.sh", "--add-phone", "--dns", "9.9.9.9")
        self.assertEqual(self.config("dhcp")["dns"]["server"], ["9.9.9.9"])
        self.assertEqual(self.config("network")["wg0"], main)

    def test_add_phone_refuses_static_uci_subnet_overlap(self):
        self.setup_router()
        network = self.config("network")
        network["other_lan"] = {"_type": "interface", "proto": "static",
                                "ipaddr": "10.10.1.1", "netmask": "255.255.0.0"}
        path = self.root / "etc/config/network"
        path.write_text(json.dumps(network))
        before = path.read_bytes()
        self.run_script("cellbridge-setup.sh", "--add-phone", success=False)
        self.assertEqual(path.read_bytes(), before)

    def test_phone_cap_and_invalid_target_are_rejected_without_edits(self):
        network = self.config("network")
        lines = []
        for n in range(8):
            network[f"wg{n}"] = {"_type": "interface", "proto": "wireguard", "cellbridge_managed": "1",
                                  "addresses": [f"10.10.{10+n}.1/24"], "listen_port": str(51820+10*n)}
            lines.append(f"wg{n} 10.10.{10+n}.1 {51820+10*n} {51821+10*n} {10*(n+1)} -")
        path = self.root / "etc/config/network"
        path.write_text(json.dumps(network))
        (self.root / "etc/cellbridge-phones.conf").write_text("\n".join(lines) + "\n")
        before = path.read_bytes()
        for args in (("--add-phone",), ("--phone", "wg8"), ("--add-phone", "--phone", "wg1"), ("--priority", "")):
            with self.subTest(args=args):
                self.run_script("cellbridge-setup.sh", *args, success=False)
                self.assertEqual(path.read_bytes(), before)


if __name__ == "__main__":
    unittest.main()
