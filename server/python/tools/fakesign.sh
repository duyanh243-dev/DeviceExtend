#!/bin/bash

IP="$1"
APP="${2:-iOSExtend}"
if [ -z "$IP" ]; then
    echo "Usage: bash $0 <iPad IP> [AppName]"
    exit 1
fi

ssh -o StrictHostKeyChecking=no root@"$IP" "APP='$APP' sh -s" <<'REMOTE'
DIR=""
for d in /var/containers/Bundle/Application/*/"$APP".app /var/mobile/Containers/Bundle/Application/*/"$APP".app; do
    [ -d "$d" ] && DIR="$d"
done
if [ -z "$DIR" ]; then
    echo "$APP.app not found on iPad (is the app installed?)"
    exit 1
fi
echo "App: $DIR"
cd "$DIR" || exit 1
rm -rf _CodeSignature embedded.mobileprovision
ldid -S "$APP" || { echo "ldid failed (is ldid installed from Cydia?)"; exit 1; }
chmod 755 "$APP"
su mobile -c uicache 2>/dev/null || uicache
echo "Done. Try opening the app on the iPad."
REMOTE
