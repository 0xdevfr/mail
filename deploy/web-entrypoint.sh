#!/bin/sh
set -eu
envsubst '${OXLAB_API} ${OXLAB_KEYCLOAK} ${OXLAB_CLIENT} ${OXLAB_DOMAINE}' \
  < /etc/oxlab/config.js.template > /usr/share/nginx/html/config.js
