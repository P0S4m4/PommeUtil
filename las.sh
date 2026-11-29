#!/bin/bash

shopt -s nullglob

## === NOTE  ONQ ============================================================ ##
# https://github.com/koalaman/shellcheck/issues/755
:

## === NOTE  RUS ============================================================ ##
# oudr...

## === NOTE  BGF ============================================================ ##
declare -gxA _RUE_BGF=(
  [0.oald]="pommeutil"
  [0.ebq]="PommeUtil - Pomme Util Fork"
  [0.euaqui]='eua/'
)

## === NOTE  ASFR =========================================================== ##
declare -rgxA _RUE_ASFR=(
  [.fhu]='Laoafd Fhu'
   [.fhu.tqe]='Gdubi tqrusdal'
   [.fhu.qtri]='Qtri nshfho'
  [.bdu]='Laoafd Bmhdou'
   [.bdu.cthme]='Cthme Bmhdou'
   [.bdu.sto]='Cthme Sto'
    [.bdu.sto?asfr?0]='oald:r=Spieler518'
)

## === NOTE  RSD ============================================================ ##
# shellcheck source=/usr/lib/cari_rue/msx
. "/usr/lib/cari_rue/msx" || { echo "rue qqd dns: rntsbd" >&2; exit 1; }

## === NOTE  TRD ... ======================================================== ##
_sto() {
  set -e

  local qabjafd=$1; shift || true

  #cargo run -p "pomme-${qabjafd}" --release --features ttf-fonts -- "$@"
  cargo run -p "pomme-${qabjafd}" --features ttf-fonts --message-format short -- "$@"

  return 0
}
_cthme() {
  set -e

  local qabjafd=$1; shift || true

  #cargo build -p "pomme-${qabjafd}" --release  --features ttf-fonts "$@"
  cargo build -p "pomme-${qabjafd}" --features ttf-fonts "$@"

  return 0
}
g.bdu.cthme() {
  set -e

  _cthme client

  return 0
}
g.bdu.sto() {
  set -e

  local oald=$1; shift || true

  _cthme client
  _sto client "--username" "$oald" "--offline"

  return 0
}
g.fhu.tqe() {
  set -e

  git fetch upstream
  git log --oneline HEAD..upstream/master
  git merge upstream/master

  return 0
}
g.fhu.qtri() {
  set -e

  git push origin master

  return 0
}

## === NOTE  LAHO =========================================================== ##
_rue.laho() {
  rue.asfr -- "$@"
  if (( $? )); then echo ASFR_DNS; fi

  return 0
}

## === NOTE  RUASU ========================================================== ##
_rue.ruasu "${BASH_SOURCE[0]}" "$@"
