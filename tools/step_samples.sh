#!/bin/sh
# Write a set of solids as STEP files, each with monogon's own report beside it, for tools/check_step.py to compare.
#
#     cargo build --release && tools/step_samples.sh /tmp/monogon-step
set -e
cd "$(dirname "$0")/.."
N=target/release/monogon
D=${1:?usage: step_samples.sh <output directory>}
mkdir -p "$D"
gen() { "$N" -e "$2" -o "$D/$1.step" > "$D/$1.txt" 2>&1 || echo "could not make $1: $(cat "$D/$1.txt")"; }
gen box '(box 2 3 4)'
gen cylinder '(cylinder 1.5 4)'
gen cone '(cone 2 0 3)'
gen frustum '(cone 2 1 3)'
gen sphere '(sphere 1.5)'
gen torus '(torus 3 1)'
gen moved '(move 5 -2 1 (rotate 1 2 3 40 (torus 3 1)))'
gen rounded '(extrude 5 [0 0] [10 0] [10 6 1] [0 6 1])'
gen dshape '(extrude 2 [0 -1 1] [0 1])'
gen lens '(extrude 2 [0 -1 0.5] [0 1 0.5])'
gen bottle '(revolve 360 [0 0] [3 0] [3 5] [1 8 -0.4] [1 10] [0 10])'
gen wedge '(revolve 100 [1 0] [3 0] [3 2] [1 2])'
gen bowl '(revolve 360 [0 -3 1] [0 3] [0 2 -1] [0 -2])'
gen hole '(- (box 6 4 1) (move 3 2 -1 (cylinder 1 3)))'
gen blind '(- (box 6 4 2) (move 3 2 1 (cylinder 1 3)))'
gen boss '(+ (box 6 4 1) (move 3 2 1 (cylinder 1 2)))'
gen void '(- (box 4 4 4) (move 2 2 2 (sphere 1)))'
gen twolumps '(+ (box 1 1 1) (move 3 0 0 (sphere 0.7)))'
gen pipes '(+ (move 0 0 -3 (cylinder 1 6)) (ry 90 (move 0 0 -3 (cylinder 0.6 6))))'
gen skew '(- (cylinder 1 4) (move 0 0 2 (rotate 1 0.3 0 70 (move 0.3 0 -3 (cylinder 0.5 6)))))'
gen lensb '(& (rotate 1 2 3 37 (sphere 1)) (move 0.3 0.9 0.2 (sphere 1)))'
gen spherebox '(- (sphere 1) (box 2 2 2))'
gen torusbox '(- (torus 3 1) (move 0 0 -2 (box 4 4 4)))'
gen conesphere '(& (cone 2 0 3) (move 0.2 0.1 1 (sphere 1.5)))'
gen oblique '(- (cylinder 1 4) (move 0 0 2.5 (ry 30 (move -2 -2 0 (box 4 4 4)))))'
gen halfcone '(- (cone 1 0 2) (move 0 -5 -5 (box 10 10 10)))'
gen slot '(- (box 6 4 1) (+ (move 2 2 0 (cylinder 0.5 1)) (move 2 1.5 0 (box 2 1 1)) (move 4 2 0 (cylinder 0.5 1))))'
gen dimple '(- (move -1 -1 -2 (box 2 2 2)) (sphere 0.5))'
gen tube '(- (cylinder 2 5) (cylinder 1 5))'
gen halftorus '(- (torus 3 1) (move -5 -5 0 (box 10 10 10)))'
# surfaces that touch at a point, where the curves they meet in cross
gen steinmetz '(& (move 0 0 -3 (cylinder 1 6)) (rx 90 (move 0 0 -3 (cylinder 1 6))))'
gen cross '(+ (move 0 0 -3 (cylinder 1 6)) (ry 90 (move 0 0 -3 (cylinder 1 6))))'
gen saddle '(- (move 0 0 -3 (cylinder 1 6)) (rx 90 (move 0 0 -3 (cylinder 1 6))))'
gen lemniscate '(- (torus 3 1) (move -5 2 -5 (box 10 10 10)))'
for script in examples/*.ngon; do
  name=$(basename "$script" .ngon)
  "$N" "$script" -o "$D/$name.step" > "$D/$name.txt"
done
echo "$(ls "$D"/*.step | wc -l | tr -d ' ') solids in $D"
