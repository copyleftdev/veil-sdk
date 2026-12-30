#!/usr/bin/env bash
set -euo pipefail

checker=$(realpath "$(dirname "$0")/check_proverif.py")
cd "${RUNNER_TEMP:?}"
sudo apt-get update -qq
sudo apt-get install --yes --no-install-recommends ocaml
digest=4871f53c32ab4a04669a060c4886ba5d9080496963fb980a9a62d2c429ceabc4
fetch=(curl --fail --location --silent --show-error --retry 2 --max-time 90 -o proverif.tar.gz)
if ! "${fetch[@]}" "https://opam.ocaml.org/cache/sha256/${digest:0:2}/$digest"; then
  "${fetch[@]}" https://bblanche.gitlabpages.inria.fr/proverif/proverif2.05.tar.gz
fi
echo "$digest  proverif.tar.gz" | sha256sum --check
tar xzf proverif.tar.gz
cd proverif2.05
./build -nointeract
PATH="$PWD:$PATH" python3 "$checker"
