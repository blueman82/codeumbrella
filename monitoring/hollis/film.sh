# shellcheck shell=bash
# The picture of `install.sh`: the ball of Hollis, the two questions and the
# steps. `install.sh` reads this file on a Mac. It works in /bin/bash 3.2.
# With no terminal, a small window, NO_COLOR, TERM=dumb or CI it does nothing,
# `film` stays empty, and the script prints its plain lines.
#
# `frames.pack.gz` beside this file holds pictures of the ball of the page as
# terminal cells, in two sizes:
#   G <glyphs>                       P <colours r;g;b>
#   S <size> <cols> <rows> <col> <row> <w> <h>    the last four: the box of the centre
#   L|B|C|D <size> <number> <row>|<row>|...       loop, bloom, centre, dim
# A cell is three characters: glyph, front colour and back colour, each one the
# place of the character in the printable ASCII characters without `|` and `\`.

film=""
case "${LC_ALL:-${LC_CTYPE:-${LANG:-UTF-8}}}" in *[Uu][Tt][Ff]8* | *[Uu][Tt][Ff]-8*) ;; *) return 0 ;; esac
[ -t 0 ] && [ -t 1 ] && [ -z "${NO_COLOR:-}" ] && [ -z "${CI:-}" ] && [ "${TERM:-dumb}" != dumb ] || return 0
size="$(stty size 2>/dev/null </dev/tty || echo '24 80')"
rows="${size%% *}" cols="${size##* }"
[ "${rows:-0}" -gt 0 ] 2>/dev/null || rows=24
[ "${cols:-0}" -gt 0 ] 2>/dev/null || cols=80
[ "$cols" -ge 60 ] && [ "$rows" -ge 24 ] || return 0
# Wide: the ball at the left and the words beside it. Narrow: the words below.
if [ "$cols" -ge 100 ]; then
  wide=1 margin=$(((cols - 101) / 2))
  [ "$margin" -ge 1 ] || margin=1
else
  wide=0 margin=$(((cols - 56) / 2))
fi
true_colour=0
case "${COLORTERM:-}" in truecolor | 24bit) true_colour=1 ;; esac

# awk writes the cells once as shell lines, in the colours of this terminal.
load_film() {
  local dir want=n
  [ "$wide" = 0 ] || want=w
  dir="$(mktemp -d "${TMPDIR:-/tmp}/codeumbrella.XXXXXX")" || return 1
  gzip -dc monitoring/hollis/frames.pack.gz 2>/dev/null | LC_ALL=C awk -v want="$want" -v tc="$true_colour" '
    function level(i) { return i ? 55 + i * 40 : 0 }
    # With 256 colours, only greys and warm colours: gold must not turn olive.
    function code(r, g, b,   n, t, best, d, y, cr, cg, cb) {
      if (tc) return "2;" r ";" g ";" b
      y = 3 * r + 6 * g + b
      if (y < 430) return "5;" (232 + int(y / 90))
      best = 1e9
      for (n = 1; n <= warms; n++) {
        t = warm[n]
        cr = level(int((t - 16) / 36)); cg = level(int((t - 16) / 6) % 6); cb = level((t - 16) % 6)
        d = 3 * (r - cr) ^ 2 + 4 * (g - cg) ^ 2 + 2 * (b - cb) ^ 2
        if (d < best) { best = d; y = t }
      }
      return "5;" y
    }
    function cells(s, from, n,   i, out, g, f, b, lf, lb) {
      lf = lb = -1
      for (i = from * 3; i < (from + n) * 3; i += 3) {
        g = index(A, substr(s, i + 1, 1)); f = index(A, substr(s, i + 2, 1)); b = index(A, substr(s, i + 3, 1))
        if (b != lb) { out = out E "[48;" colour[b] "m"; lb = b }
        if (glyph[g] != " " && f != lf) { out = out E "[38;" colour[f] "m"; lf = f }
        out = out glyph[g]
      }
      return out
    }
    BEGIN {
      E = sprintf("%c", 27); q = sprintf("%c", 39)
      warms = split("94 95 130 131 137 166 172 173 178 179 180 208 214 215 216 221 222 223 229 230 231", warm, " ")
      for (i = 33; i < 127; i++) if (i != 124 && i != 92) A = A sprintf("%c", i)
    }
    $1 == "G" { for (i = 2; i <= NF; i++) glyph[i - 1] = $i == "_" ? " " : $i; next }
    $1 == "P" { for (i = 2; i <= NF; i++) { split($i, c, ";"); colour[i - 1] = code(c[1] + 0, c[2] + 0, c[3] + 0) } next }
    $1 == "S" && $2 == want {
      W = $3; H = $4; pc = $5; pr = $6; pw = $7; ph = $8
      print "film_w=" W " film_h=" H " patch_top=" pr " patch_h=" ph; next
    }
    $2 == want {
      split(substr($0, length($1) + length($2) + length($3) + 4), row, "|")
      for (r = 1; r <= ($1 == "C" ? ph : H); r++) {
        if ($1 == "C") print "P[" ($3 - 1) * ph + r - 1 "]=" q cells(row[r], 0, pw) q
        else {
          k = $3 * H + r - 1
          print $1 "l[" k "]=" q cells(row[r], 0, pc) q
          print $1 "m[" k "]=" q cells(row[r], pc, pw) q
          print $1 "r[" k "]=" q cells(row[r], pc + pw, W - pc - pw) q
        }
      }
    }
  ' > "$dir/film.sh" || :
  Ll=() Lm=() Lr=() Bl=() Bm=() Br=() Dl=() Dm=() Dr=() P=() film_h=0
  # shellcheck disable=SC1091
  . "$dir/film.sh" || :
  rm -r "$dir" 2>/dev/null || :
  [ "$film_h" -gt 0 ] && [ -n "${Ll[0]:-}" ] && [ -n "${Br[film_h * 12 - 1]:-}" ]
}
load_film || return 0 # no good pictures: plain lines
film=1

e=$'\033'
if [ "$true_colour" = 1 ]; then
  night="$e[48;2;9;8;10m" cream="$e[38;2;232;224;210m" dim="$e[38;2;146;134;118m"
  gold="$e[38;2;240;176;70m" red="$e[38;2;240;100;90m"
else
  night="$e[48;5;232m" cream="$e[38;5;253m" dim="$e[38;5;245m" gold="$e[38;5;214m" red="$e[38;5;203m"
fi
bold="$e[1m" thin="$e[22m" off="$e[0m"
logs="$HOME/.local/share/codeumbrella/install-logs"
switch="$PWD/monitoring/hollis/switch"

# What the picture shows: loop (turns), dim (waits), bloom or lit (on).
ball=loop fill=0 bloom=0 tick=0 title=1
steps=() words=() notes=() failed=()
drawn=0 job="" tty_saved=""

# The lines at the right of the ball, or below it: the name, the steps, the text.
compose() {
  local row mark name note rest pad count=0
  lines=()
  # Beside the ball, the words start a little below its top.
  [ "$wide" = 0 ] || lines=("" "" "" "")
  for row in "${steps[@]-}" "${words[@]-}"; do count=$((count + 1)); done
  # Below the ball, 9 lines are left at 24 rows: the name goes first.
  if [ "$title" = 1 ] && { [ "$wide" = 1 ] || [ $((count + 4)) -le 9 ]; }; then
    lines+=("${gold}▄▄▄ ▄▄▄ ▄▄█ ▄▄▄ ▄ ▄ ▄▄▄▄▄ █▄▄ ▄▄▄ ▄▄▄ █ █ ▄▄▄"
      "${gold}█   █ █ █ █ █▄█ █ █ █ █ █ █ █ █   █▄█ █ █ ▄▄█"
      "${gold}█▄▄ █▄█ █▄█ █▄▄ █▄█ █ █ █ █▄█ █   █▄▄ █ █ █▄█" "")
  fi
  for row in "${steps[@]-}"; do
    [ -n "$row" ] || continue
    mark="${row%%|*}" rest="${row#*|}"
    name="${rest%%|*}" note="${rest#*|}"
    case "$mark" in
      ok) mark="${gold}●" ;; bad) mark="${red}✗" ;; warn) mark="${gold}▲" ;;
      *) set -- ◐ ◓ ◑ ◒; shift $((tick / 3 % 4)); mark="$gold$1" ;;
    esac
    printf -v pad '%-14s' "$name"
    lines+=("$mark $cream$pad$dim$note")
  done
  for row in "${words[@]-}"; do lines+=("$row"); done
}

# Builds the whole picture as one text, then writes it over the old one. It
# never erases first, and it asks the terminal to show it all at once.
frame() {
  local out i k h pad row lines=()
  compose
  out="$e[?2026h$e[?7l"
  [ "$drawn" -eq 0 ] || out="$out$e[${drawn}A"
  printf -v pad '%*s' "$margin" ''
  if [ "$wide" = 0 ]; then
    h=$((film_h + 1 + ${#lines[@]}))
  else
    h=$film_h
    [ "${#lines[@]}" -le "$h" ] || h=${#lines[@]}
  fi
  k=$((tick % 28 * film_h))
  for ((i = 0; i < h; i++)); do
    row="$night$pad"
    if [ "$i" -lt "$film_h" ]; then
      case "$ball" in
        loop)
          if [ "$fill" -gt 0 ] && [ "$i" -ge "$patch_top" ] && [ "$i" -lt $((patch_top + patch_h)) ]; then
            row="$row${Ll[k + i]}${P[(fill - 1) * patch_h + i - patch_top]}${Lr[k + i]}"
          else
            row="$row${Ll[k + i]}${Lm[k + i]}${Lr[k + i]}"
          fi ;;
        dim) row="$row${Dl[i]}${Dm[i]}${Dr[i]}" ;;
        *) row="$row${Bl[bloom * film_h + i]}${Bm[bloom * film_h + i]}${Br[bloom * film_h + i]}" ;;
      esac
      [ "$wide" = 0 ] || row="$row$night   ${lines[i]:-}"
    elif [ "$wide" = 1 ]; then
      row="$row$(printf '%*s' "$((film_w + 3))" '')${lines[i]:-}"
    elif [ "$i" -gt "$film_h" ]; then
      row="$row ${lines[i - film_h - 1]}"
    fi
    out="$out"$'\r'"$row$thin$night$e[K$off"$'\n'
  done
  # A shorter picture than the last one: clear what stays below it.
  # `cat` does the write: when the work in the background ends during a long
  # write, the printf of bash stops with "Interrupted system call".
  printf '%s' "$out$e[J$e[?7h$e[?2026l" | cat
  drawn=$h
}

# Shows a question in the picture and reads the answer. Code 0 is a yes.
ask() { # question, after the lines in `words`
  local n q_row col answer prompt="$1 [y/N] " lines=()
  words+=("" "$bold$cream$prompt$thin")
  ball=dim title=0
  # Below the ball there is room for the question only, not for the steps: a
  # picture higher than the window cannot be written over.
  if [ "$wide" = 1 ]; then title=1; else local steps=(); fi
  frame
  compose
  n=${#lines[@]}
  if [ "$wide" = 1 ]; then
    q_row=$((n - 1)) col=$((margin + film_w + 3 + ${#prompt} + 1))
  else
    q_row=$((film_h + n)) col=$((margin + 1 + ${#prompt} + 1))
  fi
  printf '%s' "$e[$((drawn - q_row))A$e[${col}G$night$bold$gold"
  # Keys from before the question are thrown away: an old Enter must not be
  # the answer.
  if [ -n "$tty_saved" ]; then
    stty -icanon min 0 time 0 </dev/tty 2>/dev/null && dd bs=1024 count=8 </dev/tty >/dev/null 2>&1
    stty "$tty_saved" </dev/tty 2>/dev/null || :
  fi
  printf '%s' "$e[?25h"
  read -r answer || { answer=; echo; }
  drawn=$((q_row + 1))
  printf '%s' "$off$e[?25l"
  [ -z "$tty_saved" ] || stty -echo </dev/tty 2>/dev/null || :
  words=() ball=loop title=1
  case "$answer" in [yY] | [yY][eE][sS]) return 0 ;; *) return 1 ;; esac
}

# Restores the terminal, also after Ctrl-C. The work in the background gets no
# Ctrl-C from the terminal, so its whole group of processes is ended here. The
# wait lets it remove what it did by half.
restore() {
  if [ -n "$job" ]; then
    kill -TERM -- "-$job" 2>/dev/null || :
    wait "$job" 2>/dev/null || :
    job=""
  fi
  [ -z "$tty_saved" ] || stty "$tty_saved" 2>/dev/null </dev/tty || :
  printf '%s' "$off$e[?2026l$e[?7h$e[?25h"
}
stopped() {
  trap '' INT TERM HUP
  restore
  printf '\nStopped by you. To start again, run ./install.sh\n'
  exit 130
}
trap restore EXIT
trap stopped INT TERM HUP
printf '%s' "$e[?25l"
if tty_saved="$(stty -g 2>/dev/null </dev/tty)"; then stty -echo 2>/dev/null </dev/tty || :; fi

# Runs work in the background, with its output in a log. The ball turns while
# it runs. It gives the code of the work.
run() { # a function that reads the state of the work, a log name, the command
  local poll="$1" status=0 n=0
  log="$logs/$2.log"
  shift 2
  mkdir -p "$logs"
  : >"$log"
  set -m
  "$@" >"$log" 2>&1 </dev/null &
  job=$!
  set +m
  while kill -0 "$job" 2>/dev/null; do
    [ $((n % 4)) -ne 0 ] || "$poll"
    frame
    tick=$((tick + 1)) n=$((n + 1))
    sleep 0.06
  done
  wait "$job" || status=$?
  job=""
  return "$status"
}
nothing() { :; }
set_step() { steps[$1]="$2|$3|$4"; }

# The questions come before all work, so that the person can walk away.
questions() {
  local state
  hollis=off history=new charts=off want_hollis=0 want_charts=0
  [ -x "$switch" ] || return 0
  state="$("$switch" state)" || return 0
  read -r hollis history charts <<<"$state"
  if [ "$hollis" = new ]; then
    words=("$bold${gold}Hollis is not on yet.$thin"
      "${cream}Hollis: a page with a voice, at your word."
      "${gold}· ${cream}about 1.5 GB            ${gold}· ${cream}uses your Claude limit"
      "${gold}· ${cream}starts with your computer"
      "${gold}· ${cream}its AI has your Claude Code permissions")
    [ "$history" = on ] || words+=("${gold}· ${cream}keeps the numbers and task texts of all runs,"
      "  ${cream}also when a run folder is removed")
    if ask "Turn on Hollis?"; then want_hollis=1; else "$switch" no hollis || :; fi
  fi
  if [ "$charts" = new ]; then
    words=("$bold${gold}Charts too?$thin"
      "${cream}Graphs of cost and time for all your runs."
      "${gold}· ${cream}needs Docker (found)  ${gold}· ${cream}starts with your computer"
      "${gold}· ${cream}downloads two images  ${gold}· ${cream}you make one password")
    [ "$history" = on ] || [ "$want_hollis" = 1 ] ||
      words+=("${gold}· ${cream}keeps the numbers and task texts of all runs")
    if ask "Add charts?"; then want_charts=1; else "$switch" no charts || :; fi
  fi
}

# What the work in the background says it does.
watch_command() {
  local n last
  if grep -q 'builds the command' "$log"; then
    n="$(grep -c '^ *Compiling' "$log" || :)"
    last="$(sed -n 's/^ *Compiling \([^ ]*\).*/\1/p' "$log" | tail -1)"
    set_step 1 work Command "building here, part $n: $last"
    words=("" "${dim}No ready-made download, so this computer builds it." "${dim}That can take some minutes.")
  fi
}
watch_hollis() {
  if grep -q '^Hollis can hear and speak' "$log"; then fill=7 && set_step 5 work Hollis "waking"
  elif grep -q '^3 of 3' "$log"; then fill=5 && set_step 5 work Hollis "voice files, 3 of 3"
  elif grep -q '^2 of 3' "$log"; then fill=3 && set_step 5 work Hollis "the voice, 2 of 3"
  elif grep -q '^1 of 3' "$log"; then set_step 5 work Hollis "the ears, 1 of 3"
  fi
}

# The command and the chat command. An error of one of them stops the script,
# with all its lines.
part() { # step number, name, poll function, function of install.sh
  set_step "$1" work "$2" ""
  if ! run "$3" "$4" "$4"; then
    set_step "$1" bad "$2" "stopped"
    words=() ball=dim
    frame
    restore
    echo
    cat "$log"
    echo "The full text is in: $log"
    exit 1
  fi
  words=()
}

# One part of Hollis. An error does not stop the install. Its lines are shown
# at the end. Code 3 of the switch: it waits for a step of the person.
extra() { # step number, name, poll function, log name, verb
  local status=0
  set_step "$1" work "$2" ""
  run "$3" "$4" "$switch" "$5" || status=$?
  case "$status" in
    0) set_step "$1" ok "$2" "on" ;;
    3) set_step "$1" warn "$2" "waiting for you" && failed+=("$4") ;;
    *) set_step "$1" bad "$2" "did not start" && failed+=("$4") ;;
  esac
  return "$status"
}

finish() { # the Hollis part, then the end of the picture
  local head="Hollis stays off." second="To turn it on: monitoring/hollis/switch on" opened=0 name
  ball=dim fill=0
  if [ "$charts" = yes ]; then want_charts=1; fi
  if [ "$want_hollis" = 1 ] && [ "$history" = new ]; then
    ball=loop
    if extra 3 History nothing history history; then notes+=("${gold}● ${cream}History is on, with task texts."); fi
  fi
  if [ "$want_charts" = 1 ]; then
    ball=loop
    if extra 4 Charts nothing charts charts; then notes+=("${gold}● ${cream}Charts ${dim}127.0.0.1:3000, user admin"); fi
  fi
  if [ "$want_hollis" = 1 ] || [ "$hollis" = on ]; then
    ball=loop
    if extra 5 Hollis watch_hollis hollis on; then
      head="Hollis is on."
      # A notice of the switch with the command `setup`: no ears and no voice.
      if grep -q '/setup$' "$log"; then
        second="You can type to Hollis. The voice is not there." && failed+=(hollis)
      elif [ "$want_hollis" = 1 ]; then
        second="Click the page to hear a hello."
      else
        head="Up to date. Hollis is on." second=""
      fi
      if [ "$want_hollis" = 1 ]; then
        if python3 "$HOME/.local/share/codeumbrella/hollis/app/server.py" --open >/dev/null 2>&1; then
          opened=1 head="Hollis is on. Your browser is open."
        else
          second="To open the page: http://127.0.0.1:8851"
        fi
      fi
      # The light blooms once, while the browser loads.
      ball=bloom
      for bloom in 0 1 2 3 4 5 6 7 8 9 10 11; do
        [ "$hollis" = on ] || { frame; sleep 0.05; }
      done
      ball=lit bloom=11
    else
      head="Hollis did not start." second="codeumbrella is installed. The cause is below."
      ball=dim
    fi
  fi

  words=("$bold$gold$head$thin" "$cream$second" "")
  [ "$charts" != nodocker ] || notes+=("${dim}Charts need Docker (Docker Desktop or OrbStack).")
  [ "$hollis" != on ] || [ "$history" = on ] || notes+=("${dim}History is off: monitoring/hollis/switch history")
  command -v codeumbrella >/dev/null || notes+=("${gold}▲ ${cream}Add ~/.cargo/bin to your PATH.")
  for name in "${notes[@]-}"; do [ -z "$name" ] || words+=("$name"); done
  words+=("${cream}In a project, type /codeumbrella and your task."
    "${dim}Keep this folder: the chat command links to it.")
  [ "$opened" = 0 ] || words+=("${dim}Later: go to 127.0.0.1:8851 and press Open Hollis.")
  steps=() title=0
  [ "$wide" = 0 ] || title=1
  frame
  restore
  trap - EXIT
  # Each line of a part with an error or a step for the person, after the picture.
  for name in "${failed[@]-}"; do
    [ -n "$name" ] || continue
    echo
    cat "$logs/$name.log"
    echo "The full text is in: $logs/$name.log"
  done
}
