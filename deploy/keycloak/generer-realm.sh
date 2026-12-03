#!/bin/sh
set -eu
reception="${1:-in.oxlab.fr}"
web="${2:-mail.oxlab.fr}"
regex=$(printf '%s' "$reception" | sed 's/[.]/[.]/g')
dossier=$(dirname "$0")
sed -e "s/__RECEPTION_REGEX__/$regex/g" -e "s/__HOTE_WEB__/$web/g" "$dossier/realm-jetable.template.json"
