#!/usr/bin/env bash
# Builds the Java mod host for one game folder: the Fabric mods in <gameDir>/javamods/ run as their own Java
# code over a generated facade game (Fabric Loader + Mixin; see crates/horizon-java-host).
#
#   java-host/build.sh <gameDir>
#
# Writes <gameDir>/javahost/: provider.jar (Fabric GameProvider), facade.jar (the facade game in intermediary
# names, generated for exactly the mods in javamods/), classpath.txt (libraries, absolute paths). Horizon starts
# the host only when javamods/ has jars, javahost/ is built and a JDK 21 is found. Rebuild after adding or
# updating a mod in javamods/.
#
# Everything is generated from the player's own files and never committed (it holds Mojang's and the mods' code):
#   MC_CLIENT_JAR    the official 1.21.5 client jar  (default: .local/minecraft/1.21.5/jars/client.jar, then
#                    %APPDATA%/.minecraft/versions/1.21.5/1.21.5.jar or ~/.minecraft/...)
#   MOJMAP           Mojang's client mappings (client.txt) for 1.21.5  (default: .local/.../mappings/client.txt)
#   MC_LIBRARIES     the libraries folder in Maven layout  (default: .local/minecraft/1.21.5/libraries/client,
#                    then ~/.minecraft/libraries)
#   HORIZON_JAVA_HOME / JAVA_HOME   a JDK 21 or newer (otherwise PATH's javac/java, /usr/lib/jvm, ...)
#   HORIZON_JAVA_HOST_CACHE         where missing Maven/Fabric jars are downloaded (default
#                    $XDG_CACHE_HOME/horizon-java-host/m2, else ~/.cache/horizon-java-host/m2)
#   HORIZON_JAVA_HOST_OFFLINE=1     do not download missing jars
#   HORIZON_JAVA_LIB_DIRS           extra library roots, separated by the platform classpath separator
#   REMAPPER_CP                      override the tiny-remapper + ASM 9.6 class path
#
# Also resolved on demand from Maven (maven.fabricmc.net / repo1.maven.org) when not in MC_LIBRARIES:
# fabric-loader 0.17.2, sponge-mixin, intermediary 1.21.5, ASM 9.8 + 9.6, tiny-remapper, mapping-io.
set -euo pipefail

[ -n "${1:-}" ] || { echo "usage: $0 <gameDir>" >&2; exit 2; }

die() { echo "[java-host] $*" >&2; exit 1; }

HERE=$(cd "$(dirname "$0")" && pwd)
OS=$(uname -s 2>/dev/null || echo unknown)
IS_WINDOWS=0
PLATFORM_NATIVE=linux
case "$OS" in
  MINGW*|MSYS*|CYGWIN*|Windows_NT) IS_WINDOWS=1; PLATFORM_NATIVE=windows ;;
  Darwin) PLATFORM_NATIVE=macos ;;
esac
SEP=':'
[ "$IS_WINDOWS" = 1 ] && SEP=';'

# Paths passed to Java/JDK tools need Windows drive paths when running under MSYS/Git Bash.
winpath() {
  if [ "$IS_WINDOWS" = 1 ] && command -v cygpath >/dev/null 2>&1; then
    cygpath -m "$1"
  else
    printf '%s\n' "$1"
  fi
}
# Windows JDK tools are .exe; MSYS sometimes needs the full name when invoked directly.
jdk_tool() {
  local name=$1
  if [ -x "$JDK/bin/$name.exe" ]; then printf '%s\n' "$JDK/bin/$name.exe"
  elif [ -x "$JDK/bin/$name" ]; then printf '%s\n' "$JDK/bin/$name"
  else printf '%s\n' "$JDK/bin/$name"
  fi
}

# ---- JDK 21+ ----
jdk_ok() {
  local h=$1
  [ -n "$h" ] && [ -f "$h/release" ] || return 1
  grep -Eq '^JAVA_VERSION="(2[1-9]|[3-9][0-9])' "$h/release" 2>/dev/null || return 1
  [ -x "$h/bin/java" ] || [ -x "$h/bin/java.exe" ]
}
jdk_jvm_lib() {
  local h=$1
  if [ "$IS_WINDOWS" = 1 ]; then
    [ -f "$h/bin/server/jvm.dll" ]
  elif [ "$OS" = Darwin ]; then
    [ -f "$h/lib/server/libjvm.dylib" ] || [ -f "$h/lib/jli/libjli.dylib" ]
  else
    [ -f "$h/lib/server/libjvm.so" ]
  fi
}

CANDIDATES=()
[ -n "${HORIZON_JAVA_HOME:-}" ] && CANDIDATES+=("$HORIZON_JAVA_HOME")
[ -n "${JAVA_HOME:-}" ] && CANDIDATES+=("$JAVA_HOME")
for tool in javac java; do
  p=$(command -v "$tool" 2>/dev/null || true)
  if [ -n "$p" ]; then
    real=$(readlink -f "$p" 2>/dev/null || printf '%s' "$p")
    cand=$(cd "$(dirname "$(dirname "$real")")" 2>/dev/null && pwd || true)
    [ -n "$cand" ] && CANDIDATES+=("$cand")
    # macOS JDK layout: .../Contents/Home/bin/java
    if [ "$(basename "$(dirname "$(dirname "$cand")")")" = "Home" ]; then CANDIDATES+=("$(dirname "$(dirname "$cand")")"); fi
  fi
done
add_jdk_dir() {
  local dir=$1
  [ -d "$dir" ] || return 0
  local p
  while IFS= read -r p; do
    [ -n "$p" ] || continue
    CANDIDATES+=("$p" "$p/Contents/Home")
  done < <(ls -1d "$dir"/*/ 2>/dev/null | sed 's#/$##' | sort -r || true)
}
if [ "$IS_WINDOWS" = 1 ]; then
  add_jdk_dir "/c/Program Files/Java"
  add_jdk_dir "/c/Program Files/Eclipse Adoptium"
  add_jdk_dir "/c/Program Files/Microsoft"
  add_jdk_dir "${LOCALAPPDATA:-}/Programs/Eclipse Adoptium"
  add_jdk_dir "$HOME/.jdks"
  add_jdk_dir "$HOME/.sdkman/candidates/java"
else
  add_jdk_dir "/usr/lib/jvm"
  add_jdk_dir "/usr/java"
  add_jdk_dir "/opt/java"
  add_jdk_dir "/opt/jdk"
  add_jdk_dir "/Library/Java/JavaVirtualMachines"
  add_jdk_dir "$HOME/.jdks"
  add_jdk_dir "$HOME/.sdkman/candidates/java"
fi

JDK=""
for j in "${CANDIDATES[@]}"; do
  if jdk_ok "$j" && jdk_jvm_lib "$j"; then JDK=$j; break; fi
done
[ -n "$JDK" ] || die "no JDK 21 or newer found: set HORIZON_JAVA_HOME or JAVA_HOME"
export JAVA_HOME="$JDK"
JAVA_BIN=$(jdk_tool java)
JAVAC_BIN=$(jdk_tool javac)
JAR_BIN=$(jdk_tool jar)
export PATH="$JDK/bin:$PATH"

# ---- inputs ----
GAME=$(cd "$1" && pwd)
OUT="$GAME/javahost"
W="$OUT/work"
REPO=$(cd "$HERE/.." && pwd)
LOCAL_MC="$REPO/.local/minecraft/1.21.5"

first_file() {
  local c
  for c in "$@"; do
    [ -n "$c" ] && [ -f "$c" ] && { printf '%s\n' "$c"; return 0; }
  done
  return 1
}
first_dir() {
  local c
  for c in "$@"; do
    [ -n "$c" ] && [ -d "$c" ] && { printf '%s\n' "$c"; return 0; }
  done
  return 1
}

if [ -z "${MC_CLIENT_JAR:-}" ]; then
  MC_CLIENT_JAR=$(first_file \
    "$LOCAL_MC/jars/client.jar" \
    "${HORIZON_DATA:+$HORIZON_DATA/jars/client.jar}" \
    "${APPDATA:+$APPDATA/.minecraft/versions/1.21.5/1.21.5.jar}" \
    "$HOME/.minecraft/versions/1.21.5/1.21.5.jar" || true)
fi
if [ -z "${MOJMAP:-}" ]; then
  MOJMAP=$(first_file \
    "$LOCAL_MC/mappings/client.txt" \
    "${HORIZON_DATA:+$HORIZON_DATA/jars/client.txt}" \
    "$HOME/.minecraft/mappings/client.txt" || true)
fi
if [ -z "${MC_LIBRARIES:-}" ]; then
  MC_LIBRARIES=$(first_dir \
    "$LOCAL_MC/libraries/client" \
    "$LOCAL_MC/libraries" \
    "${APPDATA:+$APPDATA/.minecraft/libraries}" \
    "$HOME/.minecraft/libraries" || true)
fi

shopt -s nullglob
MODS=("$GAME"/javamods/*.jar)
shopt -u nullglob
[ "${#MODS[@]}" -gt 0 ] || die "no Fabric mod jars in $GAME/javamods"
[ -n "${MC_CLIENT_JAR:-}" ] && [ -f "$MC_CLIENT_JAR" ] || die "missing MC_CLIENT_JAR (official 1.21.5 client jar); set MC_CLIENT_JAR"
[ -n "${MOJMAP:-}" ] && [ -f "$MOJMAP" ] || die "missing MOJMAP (Mojang 1.21.5 client.txt mappings); set MOJMAP"
[ -n "${MC_LIBRARIES:-}" ] && [ -d "$MC_LIBRARIES" ] || die "missing MC_LIBRARIES (Maven-layout libraries folder); set MC_LIBRARIES"

LIB_DIRS=("$MC_LIBRARIES")
[ -d "$MC_LIBRARIES/client" ] && LIB_DIRS+=("$MC_LIBRARIES/client")
[ -d "$(dirname "$MC_LIBRARIES")/client" ] && LIB_DIRS+=("$(dirname "$MC_LIBRARIES")/client")
if [ -n "${HORIZON_JAVA_LIB_DIRS:-}" ]; then
  old_ifs=$IFS; IFS="$SEP"; for d in $HORIZON_JAVA_LIB_DIRS; do [ -d "$d" ] && LIB_DIRS+=("$d"); done; IFS=$old_ifs
fi
CACHE=${HORIZON_JAVA_HOST_CACHE:-${XDG_CACHE_HOME:-$HOME/.cache}/horizon-java-host/m2}

resolve_from_dirs() {
  local rel=$1 d
  for d in "${LIB_DIRS[@]}"; do
    if [ -f "$d/$rel" ]; then printf '%s\n' "$d/$rel"; return 0; fi
  done
  if [ -f "$CACHE/$rel" ]; then printf '%s\n' "$CACHE/$rel"; return 0; fi
  return 1
}

resolve_lib() {
  local rel=$1 r
  if r=$(resolve_from_dirs "$rel"); then printf '%s\n' "$r"; return 0; fi
  [ "${HORIZON_JAVA_HOST_OFFLINE:-0}" = 1 ] && return 1
  local url base
  case "$rel" in
    net/fabricmc/*) base="https://maven.fabricmc.net" ;;
    *) base="https://repo1.maven.org/maven2" ;;
  esac
  url="$base/$rel"
  echo "[java-host] downloading $rel" >&2
  mkdir -p "$CACHE/$(dirname "$rel")"
  rm -f "$CACHE/$rel"
  if command -v curl >/dev/null 2>&1; then
    curl -fsSL --retry 2 --connect-timeout 15 "$url" -o "$CACHE/$rel" 2>/dev/null || true
  elif command -v wget >/dev/null 2>&1; then
    wget -q -T 15 -O "$CACHE/$rel" "$url" 2>/dev/null || true
  elif command -v python3 >/dev/null 2>&1; then
    python3 - "$url" "$CACHE/$rel" <<'PY' 2>/dev/null || true
import sys, urllib.request
with urllib.request.urlopen(sys.argv[1], timeout=30) as r, open(sys.argv[2], 'wb') as w:
    w.write(r.read())
PY
  fi
  if [ -s "$CACHE/$rel" ]; then printf '%s\n' "$CACHE/$rel"; return 0; fi
  rm -f "$CACHE/$rel"
  return 1
}

mkdir -p "$W/game" "$W/tools" "$W/out" "$W/build/provider" "$W/build/facade" "$W/bin"

# ---- classpath ----
# libs.txt is the Minecraft/Fabric runtime classpath in Maven layout. Windows-only natives are substituted with
# this platform's natives when present; any natives jar that is absent is skipped (the facade never loads GL).
LIBS_M=()
while IFS= read -r l || [ -n "$l" ]; do
  l=${l%%#*}
  l=$(printf '%s' "$l" | tr -d '\r' | sed 's/^[[:space:]]*//;s/[[:space:]]*$//')
  [ -n "$l" ] || continue
  # Mismatched native jars are never on the class path: try this platform's classifier locally, else skip.
  case "$l" in
    *-natives-windows.jar)
      if [ "$PLATFORM_NATIVE" != windows ]; then
        r=$(resolve_from_dirs "${l%-natives-windows.jar}-natives-$PLATFORM_NATIVE.jar" || true)
        if [ -z "$r" ] && [ "$PLATFORM_NATIVE" = macos ]; then
          r=$(resolve_from_dirs "${l%-natives-windows.jar}-natives-macos-arm64.jar" || true)
        fi
        [ -z "$r" ] && continue
        LIBS_M+=("$(winpath "$r")")
        continue
      fi
      ;;
    *-natives-linux.jar|*-natives-macos.jar|*-natives-macos-arm64.jar)
      case "$l" in
        *-natives-linux.jar) [ "$PLATFORM_NATIVE" = linux ] || continue ;;
        *-natives-macos.jar) [ "$PLATFORM_NATIVE" = macos ] || continue ;;
        *-natives-macos-arm64.jar) [ "$PLATFORM_NATIVE" = macos ] || continue ;;
      esac
      ;;
  esac
  r=$(resolve_lib "$l" || true)
  if [ -z "$r" ]; then
    case "$l" in
      *-natives-*) continue ;;
    esac
    die "missing library: $l (looked in $MC_LIBRARIES and $CACHE; set MC_LIBRARIES or unset HORIZON_JAVA_HOST_OFFLINE)"
  fi
  LIBS_M+=("$(winpath "$r")")
done < "$HERE/libs.txt"
[ "${#LIBS_M[@]}" -gt 0 ] || die "no libraries resolved"
join_cp() {
  local out="" p
  for p in "$@"; do
    if [ -z "$out" ]; then out=$p; else out="$out$SEP$p"; fi
  done
  printf '%s' "$out"
}
LIBS_CP=$(join_cp "${LIBS_M[@]}")

TOOL_JARS=(
  org/ow2/asm/asm/9.8/asm-9.8.jar
  org/ow2/asm/asm-tree/9.8/asm-tree-9.8.jar
  org/ow2/asm/asm-commons/9.8/asm-commons-9.8.jar
  org/ow2/asm/asm-analysis/9.8/asm-analysis-9.8.jar
  org/ow2/asm/asm-util/9.8/asm-util-9.8.jar
  com/google/code/gson/gson/2.11.0/gson-2.11.0.jar
)
TOOL_PATHS=()
for rel in "${TOOL_JARS[@]}"; do
  r=$(resolve_lib "$rel") || die "missing tool jar: $rel"
  TOOL_PATHS+=("$(winpath "$r")")
done
TOOLCP=$(join_cp "${TOOL_PATHS[@]}")

if [ -n "${REMAPPER_CP:-}" ]; then
  REMAPPER_CP_M=$REMAPPER_CP
else
  REMAPPER_JARS=(
    net/fabricmc/tiny-remapper/0.10.0/tiny-remapper-0.10.0.jar
    net/fabricmc/mapping-io/0.5.1/mapping-io-0.5.1.jar
    org/ow2/asm/asm/9.6/asm-9.6.jar
    org/ow2/asm/asm-analysis/9.6/asm-analysis-9.6.jar
    org/ow2/asm/asm-commons/9.6/asm-commons-9.6.jar
    org/ow2/asm/asm-tree/9.6/asm-tree-9.6.jar
    org/ow2/asm/asm-util/9.6/asm-util-9.6.jar
  )
  REMAPPER_PATHS=()
  for rel in "${REMAPPER_JARS[@]}"; do
    r=$(resolve_lib "$rel") || die "missing remapper jar: $rel"
    REMAPPER_PATHS+=("$(winpath "$r")")
  done
  REMAPPER_CP_M=$(join_cp "${REMAPPER_PATHS[@]}")
fi

INTERMEDIARY=$(resolve_lib "net/fabricmc/intermediary/1.21.5/intermediary-1.21.5.jar" || true)
[ -n "$INTERMEDIARY" ] || die "missing intermediary-1.21.5.jar (net/fabricmc/intermediary/1.21.5)"

remap() {
  local log="$W/out/remap.log"
  if ! "$JAVA_BIN" -cp "$REMAPPER_CP_M" net.fabricmc.tinyremapper.Main "$@" > "$log" 2>&1; then
    cat "$log" >&2
    exit 1
  fi
}
jc() {
  local log="$W/out/javac.log"
  if ! "$JAVAC_BIN" -nowarn -proc:none -encoding UTF-8 "$@" > "$log" 2>&1; then
    cat "$log" >&2
    exit 1
  fi
}
# Collect .java files under a directory into the global array SRC_ARGS (platform paths).
collect_sources() {
  SRC_ARGS=()
  local f
  while IFS= read -r -d '' f; do SRC_ARGS+=("$(winpath "$f")"); done < <(find "$1" -name '*.java' -print0 | sort -z)
}

t0=$(date +%s)

# 1. the game in intermediary names, and the intermediary -> Mojang names table (once per game version)
if [ ! -f "$W/game/client-intermediary.jar" ]; then
  echo "[java-host] remapping the client jar to intermediary"
  mkdir -p "$W/bin/mappings"
  if command -v unzip >/dev/null 2>&1; then
    (cd "$W/bin" && unzip -o -q "$(winpath "$INTERMEDIARY")" mappings/mappings.tiny)
  else
    (cd "$W/bin" && "$JAR_BIN" xf "$(winpath "$INTERMEDIARY")" mappings/mappings.tiny)
  fi
  remap "$(winpath "$MC_CLIENT_JAR")" "$(winpath "$W/game/client-intermediary.jar")" \
    "$(winpath "$W/bin/mappings/mappings.tiny")" official intermediary --ignoreConflicts
fi
jc -d "$(winpath "$W/bin")" -cp "$TOOLCP" \
  "$(winpath "$HERE/tools/Compose.java")" "$(winpath "$HERE/tools/Scan.java")" \
  "$(winpath "$HERE/tools/FacadeGen.java")" "$(winpath "$HERE/tools/MixinAudit.java")"
if [ ! -f "$W/tools/inter2named.tiny" ]; then
  echo "[java-host] composing intermediary -> named mappings"
  "$JAVA_BIN" -cp "$(winpath "$W/bin")$SEP$TOOLCP" Compose \
    "$(winpath "$W/bin/mappings/mappings.tiny")" "$(winpath "$MOJMAP")" "$(winpath "$W/tools/inter2named.tiny")"
fi
if [ ! -f "$W/game/client-named.jar" ]; then
  echo "[java-host] remapping the client jar to Mojang names (compile-time only)"
  remap "$(winpath "$W/game/client-intermediary.jar")" "$(winpath "$W/game/client-named.jar")" \
    "$(winpath "$W/tools/inter2named.tiny")" intermediary named --ignoreConflicts
fi

# 2. the game provider (system class path)
rm -rf "${W:?}/build/provider"/* "${W:?}/build/facade"/*
# tiny-remapper writes into existing output jars, so stale hand-written classes would survive a rebuild.
rm -f "${W:?}/build/hw-named.jar" "${W:?}/build/hw-inter.jar"
collect_sources "$HERE/provider"
jc -d "$(winpath "$W/build/provider")" -cp "$LIBS_CP" "${SRC_ARGS[@]}"
cp -r "$HERE/provider/META-INF" "$W/build/provider/"
(cd "$W/build/provider" && "$JAR_BIN" cf "$(winpath "$OUT/provider.jar")" .)

# 3. the hand-written facade (Mojang names) -> intermediary
# -g keeps the local variable table so MixinExtras @Local can find level render locals
collect_sources "$HERE/facade"
jc -g -d "$(winpath "$W/build/facade")" -cp "$(winpath "$W/game/client-named.jar")$SEP$LIBS_CP$SEP$(winpath "$OUT/provider.jar")" "${SRC_ARGS[@]}"
(cd "$W/build/facade" && "$JAR_BIN" cf "$(winpath "$W/build/hw-named.jar")" .)
remap "$(winpath "$W/build/hw-named.jar")" "$(winpath "$W/build/hw-inter.jar")" \
  "$(winpath "$W/tools/inter2named.tiny")" named intermediary "$(winpath "$W/game/client-named.jar")" "${LIBS_M[@]}"

# 4. the facade game for these mods
MODS_W=()
for f in "${MODS[@]}"; do MODS_W+=("$(winpath "$f")"); done
if ! "$JAVA_BIN" -cp "$(winpath "$W/bin")$SEP$TOOLCP$SEP$LIBS_CP" FacadeGen \
    "$(winpath "$W")" "$(winpath "$W/build/hw-inter.jar")" "$(winpath "$OUT/facade.jar")" \
    "${MODS_W[@]}" > "$W/out/facadegen.log" 2>&1; then
  cat "$W/out/facadegen.log" >&2
  exit 1
fi
tail -3 "$W/out/facadegen.log"

# 5. the runtime class path
printf '%s\n' "${LIBS_M[@]}" > "$OUT/classpath.txt"
echo "[java-host] built $OUT in $(( $(date +%s) - t0 )) s"
