#!/bin/sh
# Builds the Java mod host for one game folder: the Fabric mods in <gameDir>/javamods/ run as their own Java
# code over a generated facade game (Fabric Loader + Mixin; see crates/horizon-java-host).
#
#   java-host/build.sh <gameDir>
#
# Writes <gameDir>/javahost/: provider.jar (Fabric GameProvider), facade.jar (the facade game in intermediary
# names, generated for exactly the mods in javamods/), classpath.txt (libraries, absolute paths). Horizon starts
# the host only when javamods/ has jars, javahost/classpath.txt exists and a JDK 21 is found.
# Rebuild after adding or updating a mod in javamods/.
#
# Everything is generated from the player's own files and never committed (it holds Mojang's and the mods' code):
#   MC_CLIENT_JAR    the official 1.21.5 client jar  (default: %APPDATA%/.minecraft/versions/1.21.5/1.21.5.jar)
#   MOJMAP           Mojang's client mappings (client.txt) for 1.21.5
#   MC_LIBRARIES     the launcher's libraries folder  (default: %APPDATA%/.minecraft/libraries)
#   REMAPPER_CP      tiny-remapper 0.10 + mapping-io + asm (default: the Gradle cache)
#   HORIZON_JAVA_HOME / JAVA_HOME   a JDK 21 or newer (otherwise C:/Program Files/Java/jdk-21.0.11)
set -e
[ -n "$1" ] || { echo "usage: $0 <gameDir>"; exit 2; }
HERE=$(cd "$(dirname "$0")" && pwd)
m() { cygpath -m "$1" 2>/dev/null || echo "$1"; }
GAME=$(cd "$1" && pwd)
OUT="$GAME/javahost"
W="$OUT/work"
DATA=${HORIZON_DATA:-C:/Users/ASUS/Desktop/Projects/horizon-1.21.5-data}
APPDATA_U=$(m "${APPDATA:-C:/Users/$USERNAME/AppData/Roaming}")
# the first JDK of 21 or newer: HORIZON_JAVA_HOME, JAVA_HOME, the usual install
jdk_ok() { [ -n "$1" ] && grep -Eq '^JAVA_VERSION="(2[1-9]|[3-9][0-9])' "$1/release" 2>/dev/null; }
JDK=""
for j in "$HORIZON_JAVA_HOME" "$JAVA_HOME" "C:/Program Files/Java/jdk-21.0.11"; do
  if jdk_ok "$j"; then JDK=$j; break; fi
done
[ -n "$JDK" ] || { echo "no JDK 21 found: set HORIZON_JAVA_HOME"; exit 1; }
JAVA_HOME=$JDK
MC_CLIENT_JAR=${MC_CLIENT_JAR:-$APPDATA_U/.minecraft/versions/1.21.5/1.21.5.jar}
MOJMAP=${MOJMAP:-$DATA/jars/client.txt}
MC_LIBRARIES=${MC_LIBRARIES:-$APPDATA_U/.minecraft/libraries}
GC=C:/Users/$USERNAME/.gradle/caches/modules-2/files-2.1
REMAPPER_CP=${REMAPPER_CP:-$GC/net.fabricmc/tiny-remapper/0.10.0/107860c55afbe5d23d0f38087f7f13e55eb69bb1/tiny-remapper-0.10.0.jar;$GC/net.fabricmc/mapping-io/0.5.1/bc93c07f23c01aa65ef9bd42e4d33d1c361ca122/mapping-io-0.5.1.jar;$GC/org.ow2.asm/asm/9.6/aa205cf0a06dbd8e04ece91c0b37c3f5d567546a/asm-9.6.jar;$GC/org.ow2.asm/asm-analysis/9.6/9ce6c7b174bd997fc2552dff47964546bd7a5ec3/asm-analysis-9.6.jar;$GC/org.ow2.asm/asm-commons/9.6/f1a9e5508eff490744144565c47326c8648be309/asm-commons-9.6.jar;$GC/org.ow2.asm/asm-tree/9.6/c0cdda9d211e965d2a4448aa3fd86110f2f8c2de/asm-tree-9.6.jar;$GC/org.ow2.asm/asm-util/9.6/f77caf84eb93786a749b2baa40865b9613e3eaee/asm-util-9.6.jar}
export PATH="$(cygpath -u "$JAVA_HOME" 2>/dev/null || echo "$JAVA_HOME")/bin:$PATH"

for f in "$MC_CLIENT_JAR" "$MOJMAP" "$MC_LIBRARIES/net/fabricmc/intermediary/1.21.5/intermediary-1.21.5.jar"; do
  [ -f "$f" ] || { echo "missing: $f"; exit 1; }
done
MODS=$(ls "$GAME"/javamods/*.jar 2>/dev/null || true)
[ -n "$MODS" ] || { echo "no Fabric mod jars in $GAME/javamods"; exit 1; }

mkdir -p "$W/game" "$W/tools" "$W/out" "$W/build/provider" "$W/build/facade" "$W/bin"
LIBS=""; LIBS_SP=""
while read -r l; do
  [ -n "$l" ] || continue
  [ -f "$MC_LIBRARIES/$l" ] || { echo "missing library: $MC_LIBRARIES/$l"; exit 1; }
  LIBS="$LIBS$(m "$MC_LIBRARIES/$l");"; LIBS_SP="$LIBS_SP $(m "$MC_LIBRARIES/$l")"
done < "$HERE/libs.txt"
TOOLCP=""
for l in org/ow2/asm/asm/9.8/asm-9.8.jar org/ow2/asm/asm-tree/9.8/asm-tree-9.8.jar org/ow2/asm/asm-commons/9.8/asm-commons-9.8.jar \
         org/ow2/asm/asm-analysis/9.8/asm-analysis-9.8.jar org/ow2/asm/asm-util/9.8/asm-util-9.8.jar com/google/code/gson/gson/2.11.0/gson-2.11.0.jar; do
  TOOLCP="$TOOLCP$(m "$MC_LIBRARIES/$l");"
done
remap() { java -cp "$REMAPPER_CP" net.fabricmc.tinyremapper.Main "$@" > "$W/out/remap.log" 2>&1 || { cat "$W/out/remap.log"; exit 1; }; }
t0=$(date +%s)

# 1. the game in intermediary names, and the intermediary -> Mojang names table (once per game version)
if [ ! -f "$W/game/client-intermediary.jar" ]; then
  echo "[java-host] remapping the client jar to intermediary"
  (cd "$W/bin" && unzip -o -q "$(m "$MC_LIBRARIES/net/fabricmc/intermediary/1.21.5/intermediary-1.21.5.jar")" mappings/mappings.tiny)
  remap "$(m "$MC_CLIENT_JAR")" "$(m "$W/game/client-intermediary.jar")" "$(m "$W/bin/mappings/mappings.tiny")" official intermediary --ignoreConflicts
fi
jc() { javac -nowarn -proc:none -encoding UTF-8 "$@" > "$W/out/javac.log" 2>&1 || { cat "$W/out/javac.log"; exit 1; }; }
jc -d "$(m "$W/bin")" -cp "$TOOLCP" "$(m "$HERE/tools/Compose.java")" "$(m "$HERE/tools/Scan.java")" "$(m "$HERE/tools/FacadeGen.java")" "$(m "$HERE/tools/MixinAudit.java")"
if [ ! -f "$W/tools/inter2named.tiny" ]; then
  echo "[java-host] composing intermediary -> named mappings"
  java -cp "$(m "$W/bin");$TOOLCP" Compose "$(m "$W/bin/mappings/mappings.tiny")" "$(m "$MOJMAP")" "$(m "$W/tools/inter2named.tiny")"
fi
if [ ! -f "$W/game/client-named.jar" ]; then
  echo "[java-host] remapping the client jar to Mojang names (compile-time only)"
  remap "$(m "$W/game/client-intermediary.jar")" "$(m "$W/game/client-named.jar")" "$(m "$W/tools/inter2named.tiny")" intermediary named --ignoreConflicts
fi

# 2. the game provider (system class path)
rm -rf "$W/build/provider"/* "$W/build/facade"/*
jc -d "$(m "$W/build/provider")" -cp "$LIBS" $(find "$HERE/provider" -name "*.java" | while read -r f; do m "$f"; done)
cp -r "$HERE/provider/META-INF" "$W/build/provider/"
(cd "$W/build/provider" && jar cf "$(m "$OUT/provider.jar")" .)

# 3. the hand-written facade (Mojang names) -> intermediary
jc -d "$(m "$W/build/facade")" -cp "$(m "$W/game/client-named.jar");$LIBS$(m "$OUT/provider.jar")" \
  $(find "$HERE/facade" -name "*.java" | while read -r f; do m "$f"; done)
(cd "$W/build/facade" && jar cf "$(m "$W/build/hw-named.jar")" .)
remap "$(m "$W/build/hw-named.jar")" "$(m "$W/build/hw-inter.jar")" "$(m "$W/tools/inter2named.tiny")" named intermediary "$(m "$W/game/client-named.jar")" $LIBS_SP

# 4. the facade game for these mods
MODS_W=$(for f in $MODS; do m "$f"; done)
java -cp "$(m "$W/bin");$TOOLCP$LIBS" FacadeGen "$(m "$W")" "$(m "$W/build/hw-inter.jar")" "$(m "$OUT/facade.jar")" $MODS_W > "$W/out/facadegen.log"
tail -3 "$W/out/facadegen.log"

# 5. the runtime class path
echo "$LIBS" | tr ';' '\n' | grep -v '^$' > "$OUT/classpath.txt"
echo "[java-host] built $OUT in $(( $(date +%s) - t0 )) s"
