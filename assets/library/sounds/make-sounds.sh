#!/usr/bin/env bash
# Regenerates every sound effect in this folder from maths alone.
#
# Each sound is a formula fed to FFmpeg's aevalsrc source: sine waves,
# pitch sweeps, and noise run through a small state-variable filter. No
# recording or sample is used, so every file is Qassa's own work, released
# as CC0-1.0.
#
# Every sound is brought to about -16 LUFS (measured with loudnorm on the
# sound repeated, so very short hits are measured fairly), but its true peak
# is never allowed above -1 dBTP; short clicks therefore end up a little
# quieter than -16. The result is mono Opus in Ogg, 48 kHz, 64 kbit/s.
#
# Usage:   ./make-sounds.sh           (writes *.ogg next to this script)
#          ./make-sounds.sh pop ding  (only the named sounds)
# Needs:   ffmpeg with libopus, awk.
set -euo pipefail

cd "$(dirname "$0")"
RATE=48000
TARGET_I=-16
TARGET_TP=-1
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
ONLY=" $* "

# ---------------------------------------------------------------- helpers
# These print pieces of an aevalsrc expression. Inside one expression the
# variables are used like this:
#   0      phase of the main oscillator (osc)
#   1 2 3  low, high and band outputs of the noise filter (svf)
#   5      the filter's frequency coefficient, 6 the noise sample
#   7      seed of the noise generator
#   8 9    free (per-segment random numbers)

# osc FREQ_EXPR: advance the phase by FREQ (which may change over time) and
# leave it in var 0. Use sin(ld(0)) afterwards.
osc() { echo "st(0,ld(0)+2*PI*($1)/$RATE)"; }

# svf CUTOFF_EXPR DAMPING OUT: white noise through a state-variable filter.
# OUT is 1 for low-pass, 2 for high-pass, 3 for band-pass. Lower damping
# rings more. The cutoff may change over time.
svf() {
  echo "(st(5,2*sin(PI*min($1,12000)/$RATE));st(6,random(7)*2-1);st(1,ld(1)+ld(5)*ld(3));st(2,ld(6)-ld(1)-$2*ld(3));st(3,ld(3)+ld(5)*ld(2));ld($3))"
}

# note FREQ START DECAY: a plucked sine that starts at START seconds.
note() { echo "gte(t,$2)*sin(2*PI*$1*(t-$2))*exp(-$3*(t-$2))"; }

# bell FREQ START DECAY: a sine plus two inharmonic partials, like a small bell.
bell() {
  echo "gte(t,$2)*(sin(2*PI*$1*(t-$2))*exp(-$3*(t-$2))+0.45*sin(2*PI*$1*2.76*(t-$2))*exp(-2*$3*(t-$2))+0.2*sin(2*PI*$1*5.4*(t-$2))*exp(-3.5*$3*(t-$2)))"
}

# brass FREQ: a bright tone made of six harmonics, at a fixed pitch.
brass() {
  local w="2*PI*$1*t"
  echo "(sin($w)+0.5*sin(2*$w)+0.33*sin(3*$w)+0.25*sin(4*$w)+0.2*sin(5*$w)+0.16*sin(6*$w))"
}

# seg RATE SEED: a random number from 0 to 1 that stays the same for
# 1/RATE seconds, left in var 9.
seg() { echo "st(9,sin(floor(t*$1)*12.9898+$2)*43758.5453);st(9,ld(9)-floor(ld(9)))"; }

# make NAME SECONDS EXPRESSION [EXTRA_FILTERS]
make() {
  local name=$1 dur=$2 expr=$3 extra=${4:-}
  if [[ "$ONLY" != "  " && "$ONLY" != *" $name "* ]]; then return; fi
  local raw="$TMP/$name.wav"
  local chain="afade=t=out:st=$(awk "BEGIN{print $dur-0.012}"):d=0.012"
  [[ -n "$extra" ]] && chain="$extra,$chain"
  ffmpeg -hide_banner -loglevel error -y \
    -f lavfi -i "aevalsrc='$expr':s=$RATE:d=$dur" \
    -af "$chain" -c:a pcm_f32le "$raw"

  # Measure: pad to at least half a second, repeat to 4 s, read loudness.
  local period
  period=$(awk "BEGIN{d=$dur; if (d<0.5) d=0.5; printf \"%d\", d*$RATE}")
  local stats
  stats=$(ffmpeg -hide_banner -nostats -i "$raw" -af \
    "apad=whole_len=$period,aloop=loop=-1:size=$period,atrim=0:4,loudnorm=I=$TARGET_I:TP=$TARGET_TP:print_format=json" \
    -f null - 2>&1 | tr -d ' "\t,')
  local in_i in_tp
  in_i=$(echo "$stats" | awk -F: '$1=="input_i"{print $2}')
  in_tp=$(echo "$stats" | awk -F: '$1=="input_tp"{print $2}')
  local gain
  gain=$(awk "BEGIN{a=$TARGET_I-($in_i); b=$TARGET_TP-0.3-($in_tp); g=(a<b)?a:b; printf \"%.2f\", g}")

  ffmpeg -hide_banner -loglevel error -y -i "$raw" \
    -af "volume=${gain}dB" -ac 1 -ar $RATE \
    -c:a libopus -b:a 64k -application audio -map_metadata -1 \
    -metadata title="$name" -metadata copyright="CC0-1.0, Qassa contributors" \
    "$name.ogg"
  printf '%-16s %5ss  in %6s LUFS / %6s dBTP  gain %6s dB\n' "$name" "$dur" "$in_i" "$in_tp" "$gain"
}

# ---------------------------------------------------------------- whooshes
make whoosh-soft 0.6  "$(svf '300+2700*pow(sin(PI*t/0.6),2)' 0.5 3)*pow(sin(PI*t/0.6),2)"
make whoosh-fast 0.35 "$(svf '500+4000*pow(sin(PI*t/0.35),2)' 0.5 3)*pow(sin(PI*t/0.35),2)"
make whoosh-long 1.2  "$(svf '200+2200*pow(sin(PI*t/1.2),2)' 0.45 3)*pow(sin(PI*t/1.2),2)"
make swoosh-up   0.7  "$(svf '300*pow(20,t/0.7)' 0.4 3)*pow(t/0.7,1.5)*(1-pow(t/0.7,6))"
make swoosh-down 0.7  "$(svf '6000*pow(0.05,t/0.7)' 0.4 3)*(1-pow(1-t/0.7,6))*pow(1-t/0.7,1.5)"
make swish-air   0.4  "$(svf '2000+3000*t/0.4' 0.7 2)*pow(sin(PI*t/0.4),2)"

# ---------------------------------------------------------------- pops, clicks
make pop         0.14 "$(osc '300+700*exp(-40*t)');sin(ld(0))*exp(-30*t)*min(1,t/0.002)"
make pop-bubble  0.16 "$(osc '250+1100*(1-exp(-30*t))');sin(ld(0))*exp(-25*t)*min(1,t/0.003)"
make pop-double  0.35 "$(osc 'if(lt(t,0.15),300+700*exp(-40*t),420+900*exp(-40*(t-0.15)))');sin(ld(0))*exp(-30*mod(t,0.15))*min(1,mod(t,0.15)/0.002)*if(lt(t,0.15),1,0.85)"
make click       0.05 "(random(7)*2-1)*exp(-200*t)*0.6+sin(2*PI*2200*t)*exp(-150*t)"
make click-soft  0.06 "$(svf 1500 0.7 1)*exp(-120*t)+0.5*sin(2*PI*900*t)*exp(-100*t)"
make tick        0.05 "sin(2*PI*3200*t)*exp(-180*t)+0.5*sin(2*PI*5100*t)*exp(-250*t)"
make water-drop  0.25 "$(osc '500+1500*(1-exp(-25*t))');sin(ld(0))*exp(-18*t)*min(1,t/0.002)"

# ---------------------------------------------------------------- tones, bells
make ding          1.4 "$(bell 880 0 3)*min(1,t/0.002)"
make ding-high     1.1 "$(bell 1318.5 0 3.5)*min(1,t/0.002)"
make chime-up      1.3 "$(bell 1046.5 0 5)+$(bell 1318.5 0.15 5)+$(bell 1568 0.3 4)"
make notification  0.6 "$(note 987.8 0 9)+$(note 1480 0.13 8)+0.2*$(note 2960 0.13 14)"
make success       0.9 "$(note 523.3 0 5)+$(note 659.3 0.08 5)+$(note 784 0.16 5)+$(note 1046.5 0.24 4)"
make error-buzz    0.5 "(sin(2*PI*150*t)+0.5*sin(2*PI*300*t)+0.33*sin(2*PI*450*t))*lt(mod(t,0.22),0.16)*min(1,mod(t,0.22)/0.005)"
make coin          0.45 "if(lt(t,0.07),sin(2*PI*1046.5*t),sin(2*PI*1568*t)*exp(-7*(t-0.07)))*(1+0.3*sin(2*PI*3*1046.5*t)*lt(t,0.07))*min(1,t/0.002)"
make wrong-buzzer  0.8 "($(brass 110)+$(brass 116.5))*min(1,t/0.01)*min(1,(0.8-t)/0.1)" "lowpass=f=1800"
make tick-tock     2.0 "sin(2*PI*if(lt(mod(t,1),0.5),2500,1600)*t)*exp(-120*mod(t,0.5))+0.4*sin(2*PI*if(lt(mod(t,1),0.5),4100,2700)*t)*exp(-200*mod(t,0.5))"
make sparkle       1.3 "$(seg 14 3);sin(2*PI*(2000+3000*ld(9))*t)*exp(-40*mod(t,1/14))*(1-t/1.3)"
make cash-register 1.3 "$(svf 1200 0.5 3)*exp(-150*mod(t,0.03))*lt(t,0.12)*0.8+0.8*$(bell 2637 0.12 4)" "aecho=0.6:0.4:25:0.25"

# ---------------------------------------------------------------- risers, hits
make riser       2.0 "$(osc '200+1000*pow(t/2,2)');$(svf '300*pow(25,t/2)' 0.3 3)*pow(t/2,2)*0.8+0.3*sin(ld(0))*pow(t/2,2)"
make riser-short 1.0 "$(osc '250+1200*pow(t,2)');$(svf '400*pow(20,t)' 0.3 3)*pow(t,2)*0.8+0.3*sin(ld(0))*pow(t,2)"
make downlifter  1.5 "$(osc '150+1050*pow(1-t/1.5,2)');($(svf '6000*pow(1/30,t/1.5)' 0.35 3)*0.8+0.3*sin(ld(0)))*pow(1-t/1.5,1.5)*min(1,t/0.02)"
make impact      1.0 "$(osc '55+80*exp(-20*t)');sin(ld(0))*exp(-4*t)*min(1,t/0.002)+0.6*$(svf '100+2500*exp(-8*t)' 0.7 1)*exp(-10*t)"
make boom        1.8 "$(osc '40+70*exp(-12*t)');sin(ld(0))*exp(-2.2*t)*min(1,t/0.003)+0.7*$(svf '80+1500*exp(-5*t)' 0.7 1)*exp(-4*t)"
make bass-drop   1.6 "$(osc '35+130*exp(-3.5*t)');(sin(ld(0))+0.3*sin(2*ld(0)))*min(1,t/0.01)*exp(-1.2*t)"
make hit-punch   0.3 "$(osc '70+150*exp(-50*t)');sin(ld(0))*exp(-14*t)*min(1,t/0.001)+0.5*(random(7)*2-1)*exp(-300*t)"
make thud        0.4 "$(osc '60+40*exp(-30*t)');sin(ld(0))*exp(-12*t)*min(1,t/0.002)"
make laser       0.4 "$(osc '200+2200*exp(-12*t)');(sin(ld(0))+0.3*sin(3*ld(0)))*exp(-5*t)*min(1,t/0.002)"
make heartbeat   1.7 "$(osc '45+25*exp(-30*mod(t,0.85))');sin(ld(0))*(exp(-18*mod(t,0.85))*lt(mod(t,0.85),0.22)+0.8*gte(mod(t,0.85),0.22)*exp(-18*(mod(t,0.85)-0.22)))*min(1,mod(mod(t,0.85),0.22)/0.003)"

# ---------------------------------------------------------------- things
make typing         2.0 "$(svf 3000 0.6 3)*(exp(-90*mod(t,0.137))+0.8*exp(-90*mod(t+0.05,0.211))+0.6*exp(-90*mod(t+0.11,0.293)))" "highpass=f=400"
make typewriter     2.4 "$(svf 1800 0.5 3)*lt(t,1.8)*(exp(-70*mod(t,0.17))+0.7*exp(-70*mod(t+0.07,0.23)))+0.7*$(bell 2093 1.95 5)"
make camera-shutter 0.35 "$(svf 4000 0.3 3)*(exp(-60*t)+0.8*gte(t,0.11)*exp(-50*(t-0.11)))"
make glitch         0.6 "$(seg 28 1);$(osc '100+1900*ld(9)');floor(if(gt(ld(9),0.25),(2*gt(sin(ld(0)),0)-1)*0.5,(random(7)*2-1)*0.4)*6)/6"
make glitch-short   0.3 "$(seg 40 7);$(osc '300+2500*ld(9)');floor(if(gt(ld(9),0.2),(2*gt(sin(ld(0)),0)-1)*0.5,(random(7)*2-1)*0.4)*4)/4"
make boing          0.9 "$(osc '220+120*exp(-4*t)*sin(2*PI*11*t)+180*t');(sin(ld(0))+0.4*sin(2*ld(0)))*exp(-3*t)*min(1,t/0.005)"
make slide-up       0.8 "$(osc '400*pow(4,t/0.8)+6*sin(2*PI*6*t)');sin(ld(0))*min(1,t/0.05)*min(1,(0.8-t)/0.08)"
make slide-down     0.8 "$(osc '1600*pow(0.25,t/0.8)+6*sin(2*PI*6*t)');sin(ld(0))*min(1,t/0.05)*min(1,(0.8-t)/0.08)"
make record-scratch 0.55 "$(osc '60+500*abs(sin(2*PI*3.6*t))');(0.6*$(svf '800+2500*abs(sin(2*PI*3.6*t))' 0.25 3)+0.4*(2*(ld(0)/(2*PI)-floor(ld(0)/(2*PI)))-1))*min(1,t/0.01)*(1-t/0.55)"
make applause-burst 2.5 "$(svf 2000 0.8 3)*(0.3+exp(-60*mod(t,0.09))+exp(-60*mod(t+0.03,0.113))+exp(-60*mod(t+0.05,0.127))+exp(-60*mod(t+0.07,0.151))+exp(-60*mod(t+0.01,0.173))+exp(-60*mod(t+0.04,0.197)))*min(1,t/0.3)*min(1,(2.5-t)/0.8)"
make crickets       2.5 "0.5*sin(2*PI*4400*t)*pow(sin(PI*30*t),2)*lt(mod(t,0.6),0.15)+0.4*sin(2*PI*4700*t)*pow(sin(PI*34*t),2)*lt(mod(t+0.3,0.7),0.12)"
make drum-roll      2.4 "$(svf 2500 0.5 3)*(lt(t,2)*exp(-60*mod(t,1/22))*(0.2+0.8*t/2)+1.5*gte(t,2)*exp(-4*(t-2)))"
make dramatic-sting 2.4 "$(osc 'if(lt(t,0.6),130.8,92.5)');(sin(ld(0))+0.5*sin(2*ld(0))+0.33*sin(3*ld(0))+0.25*sin(4*ld(0))+0.2*sin(5*ld(0))+0.5*sin(0.5*ld(0)))*if(lt(t,0.3),min(1,t/0.015)*exp(-6*t),if(lt(t,0.6),min(1,(t-0.3)/0.015)*exp(-6*(t-0.3)),min(1,(t-0.6)/0.02)*exp(-1.3*(t-0.6))))" "lowpass=f=2500,aecho=0.7:0.5:60:0.3"
make tada           1.3 "if(lt(t,0.15),($(brass 392)+$(brass 493.9))*min(1,t/0.01)*exp(-8*t),($(brass 523.3)+$(brass 659.3)+$(brass 784))*min(1,(t-0.15)/0.01)*exp(-2*(t-0.15)))" "lowpass=f=3500,aecho=0.6:0.4:40:0.25"
