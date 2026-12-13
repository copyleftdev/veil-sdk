#!/usr/bin/env bash
set -euo pipefail

checker=$(realpath "$(dirname "$0")/check_proverif.py")
cd "${RUNNER_TEMP:?}"
sudo apt-get update -qq
sudo apt-get install --yes --no-install-recommends ocaml
curl --fail --location --silent --show-error --retry 3 --max-time 90 \
  https://bblanche.gitlabpages.inria.fr/proverif/proverif2.05.tar.gz -o proverif.tar.gz
echo '4871f53c32ab4a04669a060c4886ba5d9080496963fb980a9a62d2c429ceabc4  proverif.tar.gz' | sha256sum --check
tar xzf proverif.tar.gz
cd proverif2.05
./build -nointeract
PATH="$PWD:$PATH" python3 "$checker"
