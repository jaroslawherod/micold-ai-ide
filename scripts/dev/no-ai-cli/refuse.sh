#!/bin/sh
# Stands in, during a test run, for an AI CLI the host has installed (#3510); see test-env.sh.
echo "a test run does not start the installed ${0##*/} (scripts/dev/test-env.sh)" >&2
exit 1
