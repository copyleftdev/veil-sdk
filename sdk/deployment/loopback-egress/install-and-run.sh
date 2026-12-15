#!/usr/bin/env bash
# Invoked by launch.sh after unshare; never edit the launcher's network namespace.
set -euo pipefail
parent_ns=$1
uid=$2
gid=$3
shift 3
[[ $(readlink /proc/self/ns/net) != "$parent_ns" && $uid =~ ^[1-9][0-9]*$ && $gid =~ ^[0-9]+$ ]]
[[ $(/usr/sbin/ip -o link show | cut -d: -f2 | xargs) == lo ]]
/usr/sbin/nft -f - <<'RULES'
table inet veil_egress {
  chain outbound {
    type filter hook output priority filter; policy drop;
    ct state established accept
    ip daddr 127.0.0.1 tcp dport { 18101, 18102 } accept
  }
}
RULES
/usr/sbin/ip link set lo up
exec /usr/bin/setpriv --reuid="$uid" --regid="$gid" --clear-groups \
    --inh-caps=-all --ambient-caps=-all --bounding-set=-all --no-new-privs -- "$@"
