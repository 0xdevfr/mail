#!/bin/sh
set -eu
envsubst '${BUVARD_API} ${BUVARD_KEYCLOAK} ${BUVARD_CLIENT} ${BUVARD_DOMAINE}' \
  < /etc/buvard/config.js.template > /usr/share/nginx/html/config.js
