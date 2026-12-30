#!/bin/sh
# CellBridge app provisioning helper. Runs on the router beside the other
# CellBridge scripts. The phone app uploads all four scripts and invokes this
# wrapper; it never needs SFTP and the router never sees the phone's private
# key. POSIX sh / BusyBox ash only.
#
#   sh cellbridge-provision.sh check-internet
#       Exit 0 when setup can run: the router has working internet, or it
#       has every package setup would download. 75 otherwise: callers must
#       wait and retry rather than proceeding.
#
#   sh cellbridge-provision.sh feeds
#       Read-only. Prints one CELLBRIDGE-FEEDS: JSON line: the hosts of the
#       router's HTTPS opkg package feeds. The app lets only these be fetched
#       when it relays downloads for a router with no internet.
#
#   With CELLBRIDGE_PROXY=http://127.0.0.1:PORT set, check-internet and register
#       treat an offline router as able to download: opkg (and only opkg) is
#       pointed at that proxy, which the app tunnels to the phone's connection.
#
#   sh cellbridge-provision.sh list-phones [PHONE_PUBLIC_KEY]
#       Read-only. Prints one CELLBRIDGE-PHONES: JSON line on stdout: each
#       phone's interface, priority, label, seconds since its last handshake
#       (null when it never connected) and whether it is the phone with the
#       given public key. No key material is included.
#
#   sh cellbridge-provision.sh register PHONE_PUBLIC_KEY PRIORITY [REPLACE_IF|-] [NAME]
#       NAME labels the phone (letters, digits, dot, dash, underscore).
#       Serialize registration, verify internet, then configure or reuse the
#       phone whose public key matches. Prints diagnostics on stderr and one
#       CELLBRIDGE1: setup payload on stdout. PRIORITY is 1-10, 1 highest.
#       REPLACE_IF (wg0-wg7) puts a new phone in that existing phone's slot.
#
#   sh cellbridge-provision.sh repair wgN
#       Removes a slot an interrupted setup left half-made: in UCI, not in the
#       phone inventory, no peer, and not someone else's tunnel. Refuses
#       anything else, so it can never remove a registered phone.
#
#   sh cellbridge-provision.sh reorder wgA wgB ...
#       Gives every registered phone a priority from its place in the list
#       (first is 1). The list must name each phone exactly once.
#
#   sh cellbridge-provision.sh set-phone wgN PRIORITY [NAME]
#       Changes a registered phone's priority (1-10, unused) and name only.
set -u

SCRIPT_DIR=$(CDPATH= cd "$(dirname "$0")" && pwd) || exit 1
SETUP=$SCRIPT_DIR/cellbridge-setup.sh
MONITOR=$SCRIPT_DIR/cellbridge-failover.sh
REVERT=$SCRIPT_DIR/cellbridge-revert.sh
LOCK_DIR=${CELLBRIDGE_PROVISION_LOCK:-/var/run/cellbridge-provision.lock}

HEALTH_URLS='https://1.1.1.1/cdn-cgi/trace https://1.0.0.1/cdn-cgi/trace'

log() { printf '%s\n' "$*" >&2; }
die() { printf 'error: %s\n' "$*" >&2; exit 1; }

internet_works() {
	for url in $HEALTH_URLS; do
		if command -v curl >/dev/null 2>&1; then
			code=$(curl --ipv4 --noproxy '*' --silent --fail \
				--connect-timeout 3 --max-time 8 \
				--output /dev/null --write-out '%{http_code}' "$url" 2>/dev/null) || continue
			[ "$code" = 200 ] && return 0
		elif command -v wget >/dev/null 2>&1; then
			# BusyBox wget has no --write-out; a successful TLS fetch is enough.
			wget -q -O /dev/null --timeout=8 "$url" 2>/dev/null && return 0
		else
			die "neither curl nor wget is available for the internet check"
		fi
	done
	return 1
}

# Setup downloads only what is missing: with all of it installed it needs no
# internet, as when the phone being set up is the router's only uplink.
has_everything() {
	command -v curl >/dev/null 2>&1 || return 1
	command -v wg >/dev/null 2>&1 || return 1
	ip -Version 2>/dev/null | grep -q iproute2 || return 1
	[ -s /etc/ssl/certs/ca-certificates.crt ] || return 1
	ip link del dev cbprobe0 >/dev/null 2>&1 || true
	ip link add dev cbprobe0 type wireguard >/dev/null 2>&1 || return 1
	ip link del dev cbprobe0 >/dev/null 2>&1 || true
}

check_internet() {
	internet_works && { log 'Router internet is available'; return 0; }
	if has_everything; then
		log 'Router internet is unavailable, but setup has everything it needs'
		return 0
	fi
	if [ -n "${CELLBRIDGE_PROXY:-}" ]; then
		log 'Router internet is unavailable; package downloads will use the phone connection'
		return 0
	fi
	log 'Router internet is unavailable; waiting for the user to restore it'
	return 75
}

feeds() {
	hosts=$(cat /etc/opkg.conf /etc/opkg/*.conf 2>/dev/null | awk '
		$1 == "src" || $1 == "src/gz" {
			url = $3
			if (url !~ /^https:\/\//) next
			sub(/^https:\/\//, "", url)
			sub(/\/.*/, "", url)
			if (url !~ /^[A-Za-z0-9.-]+$/) next
			print tolower(url)
		}' | sort -u)
	json=
	for host in $hosts; do
		json="$json${json:+,}\"$host\""
	done
	printf 'CELLBRIDGE-FEEDS:[%s]\n' "$json"
}

acquire_lock() {
	# BusyBox often lacks flock; an atomic mkdir is a portable mutex. A stale
	# lock from a killed run is reported so the operator can remove it.
	if ! mkdir "$LOCK_DIR" 2>/dev/null; then
		die "another CellBridge setup is running; if not, remove $LOCK_DIR and retry"
	fi
	trap 'rmdir "$LOCK_DIR" 2>/dev/null || true' 0
	trap 'exit 129' HUP
	trap 'exit 130' INT
	trap 'exit 143' TERM
}

# Slots left by an interrupted add: present in UCI, absent from the phone
# inventory, no peer, and not someone else's tunnel (a foreign interface has a
# protocol and no CellBridge mark).
stale_slots() {
	_inventory=$(sh "$SETUP" --list-phones) || return 1
	_i=0
	while [ "$_i" -lt 8 ]; do
		_n=wg$_i
		_i=$((_i + 1))
		printf '%s\n' "$_inventory" | awk -v n="$_n" '$1==n {f=1} END {exit !f}' && continue
		[ -n "$(uci -q get "network.$_n")" ] || continue
		[ -z "$(uci -q get "network.@wireguard_${_n}[0]")" ] || continue
		[ -z "$(uci -q get "network.$_n.proto")" ] || [ "$(uci -q get "network.$_n.cellbridge_managed")" = 1 ] || continue
		printf '%s\n' "$_n"
	done
}

list_phones() {
	own_key=${1:-}
	case "$own_key" in
		'') : ;;
		*[!A-Za-z0-9+/=]*) die "invalid phone public key" ;;
		*) [ "${#own_key}" -eq 44 ] || die "invalid phone public key" ;;
	esac
	[ -f "$SETUP" ] || die "cellbridge-setup.sh must be beside this script"
	[ -f "$MONITOR" ] || die "cellbridge-failover.sh must be beside this script"
	inventory=$(sh "$SETUP" --list-phones) || die "cannot read the phone list"
	now=$(date +%s)
	json=
	while read -r iface _ _ _ priority label; do
		case "$iface" in wg[0-7]) : ;; *) continue ;; esac
		[ "$label" != - ] || label=
		stamp=$(wg show "$iface" latest-handshakes 2>/dev/null | awk 'NR==1 {print $2}')
		case "$stamp" in
			''|*[!0-9]*|0) age=null ;;
			*) age=$((now - stamp)); [ "$age" -ge 0 ] || age=0 ;;
		esac
		current=false
		if [ -n "$own_key" ] && [ "$(uci -q get "network.@wireguard_${iface}[0].public_key")" = "$own_key" ]; then
			current=true
		fi
		json="$json${json:+,}{\"interface\":\"$iface\",\"priority\":$priority,\"label\":\"$label\",\"handshakeAgeSeconds\":$age,\"current\":$current}"
	done <<EOF
$inventory
EOF
	stale=
	for name in $(stale_slots); do stale="$stale${stale:+,}\"$name\""; done
	printf 'CELLBRIDGE-PHONES:{"phones":[%s],"stale":[%s]}\n' "$json" "$stale"
}

register() {
	key=${1:-}
	priority=${2:-}
	replace=${3:-}
	[ "$replace" != - ] || replace=
	name=${4:-}
	case "$name" in *[!A-Za-z0-9_.-]*) die "invalid phone name" ;; esac
	[ "${#name}" -le 64 ] || die "the phone name is too long"
	[ -n "$key" ] || die "register needs a phone public key"
	[ -n "$priority" ] || die "register needs a priority between 1 and 10"
	case "$priority" in *[!0-9]*) die "priority must be a number between 1 and 10" ;; esac
	[ "$priority" -ge 1 ] && [ "$priority" -le 10 ] || die "priority must be between 1 and 10"
	case "$replace" in ''|wg[0-7]) : ;; *) die "the phone to replace must be wg0 through wg7" ;; esac
	acquire_lock
	check_internet || exit 75
	[ -f "$SETUP" ] || die "cellbridge-setup.sh must be beside this script"
	[ -f "$MONITOR" ] || die "cellbridge-failover.sh must be beside this script"
	# Not exec: the EXIT trap must outlive the setup call to release the lock.
	if [ -n "$replace" ]; then
		sh "$SETUP" --register --app-output --replace "$replace" \
			--phone-public-key "$key" --priority "$priority" ${name:+--label "$name"}
	else
		sh "$SETUP" --register --app-output \
			--phone-public-key "$key" --priority "$priority" ${name:+--label "$name"}
	fi
}

repair() {
	slot=${1:-}
	case "$slot" in wg[0-7]) : ;; *) die "repair needs a slot, wg0 through wg7" ;; esac
	acquire_lock
	[ -f "$SETUP" ] || die "cellbridge-setup.sh must be beside this script"
	stale_slots | grep -qx "$slot" || die "$slot is not an unfinished setup; nothing was changed"
	for sec in $(uci -q show firewall | awk -F'[.=]' '/=zone$/ {print $2}'); do
		[ "$(uci -q get "firewall.$sec.name")" = vpn ] && uci -q del_list "firewall.$sec.network=$slot"
	done
	uci -q delete "network.$slot" || die "could not remove $slot"
	uci commit network && uci commit firewall || die "could not save the router configuration"
	log "Removed the unfinished $slot"
}

reorder() {
	[ $# -ge 1 ] || die "reorder needs the phones in their new order"
	for slot in "$@"; do
		case "$slot" in wg[0-7]) : ;; *) die "reorder takes slots, wg0 through wg7" ;; esac
	done
	acquire_lock
	[ -f "$SETUP" ] || die "cellbridge-setup.sh must be beside this script"
	sh "$SETUP" --reorder "$*" >&2
}

set_phone() {
	slot=${1:-}
	priority=${2:-}
	name=${3:-}
	case "$slot" in wg[0-7]) : ;; *) die "set-phone needs a slot, wg0 through wg7" ;; esac
	case "$priority" in ''|*[!0-9]*) die "priority must be a number between 1 and 10" ;; esac
	[ "$priority" -ge 1 ] && [ "$priority" -le 10 ] || die "priority must be between 1 and 10"
	case "$name" in *[!A-Za-z0-9_.-]*) die "invalid phone name" ;; esac
	[ "${#name}" -le 64 ] || die "the phone name is too long"
	acquire_lock
	[ -f "$SETUP" ] || die "cellbridge-setup.sh must be beside this script"
	# The script itself refuses an unknown slot and a priority another phone holds.
	sh "$SETUP" --phone "$slot" --priority "$priority" ${name:+--label "$name"} >&2
}

# `revert` is intentionally not offered here; recovery stays a deliberate,
# PC-driven action so an in-app mistake cannot silently tear down routing.
case "${1:-}" in
	check-internet) check_internet ;;
	feeds) feeds ;;
	list-phones) shift; list_phones "$@" ;;
	register) shift; register "$@" ;;
	repair) shift; repair "$@" ;;
	set-phone) shift; set_phone "$@" ;;
	reorder) shift; reorder "$@" ;;
	-h|--help|"")
		printf 'Usage: %s [check-internet|feeds|list-phones [KEY]|register KEY PRIORITY [REPLACE_IF|-] [NAME]|repair wgN|set-phone wgN PRIORITY [NAME]|reorder wgA wgB ...]\n' "$0" >&2
		[ "${1:-}" = "-h" ] || [ "${1:-}" = "--help" ] || exit 1
		;;
	*) printf 'Usage: %s [check-internet|feeds|list-phones [KEY]|register KEY PRIORITY [REPLACE_IF|-] [NAME]|repair wgN|set-phone wgN PRIORITY [NAME]]\n' "$0" >&2; exit 1 ;;
esac
