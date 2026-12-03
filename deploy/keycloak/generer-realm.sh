#!/bin/sh
set -eu
if [ $# -ne 1 ]; then
  echo "usage : $0 <domaine>   (ex. : $0 exemple.fr)" >&2
  exit 1
fi
domaine="$1"
regex=$(printf '%s' "$domaine" | sed 's/[.]/[.]/g')
dossier=$(dirname "$0")
sed -e "s/__DOMAINE_REGEX__/$regex/g" -e "s/__DOMAINE__/$domaine/g" "$dossier/realm-jetable.template.json"
