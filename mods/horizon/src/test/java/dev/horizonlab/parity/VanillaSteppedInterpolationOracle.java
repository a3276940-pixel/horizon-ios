package dev.horizonlab.parity;

import java.io.PrintWriter;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;
import net.minecraft.SharedConstants;
import net.minecraft.core.BlockPos;
import net.minecraft.server.Bootstrap;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.InterpolationHandler;
import net.minecraft.world.entity.decoration.ArmorStand;
import net.minecraft.world.phys.AABB;
import net.minecraft.world.phys.Vec3;

/**
 * 1.21.5 entity position/rotation interpolation oracle.
 *
 * <p>1.21.5 has only the linear {@link InterpolationHandler}
 * ({@code interpolateTo}, {@code interpolate}, {@code position}/{@code yRot}/
 * {@code xRot}, {@code setInterpolationLength}, {@code cancel}, attached to
 * living entities and driven by {@code Entity.moveOrInterpolateTo}); 26.3's
 * {@code SteppedInterpolationHandler.InterpolationData}, {@code PositionPath},
 * {@code PositionStep} and {@code PositionAndRotation} classes do not exist,
 * so stepped {@code move S} input lines are rejected.
 *
 * <p>Input (args[0]), one event per line:
 * <ul>
 *   <li>{@code case STEPS X Y Z YAW PITCH}: fresh real {@code ArmorStand} at
 *       that position/rotation with its handler's interpolation length set to
 *       STEPS;</li>
 *   <li>{@code move L X Y Z [-|R YAW PITCH]} or {@code move N [-|R YAW PITCH]}:
 *       a position, or rotation-only, update through the real
 *       {@code Entity.moveOrInterpolateTo}; {@code -} keeps the current
 *       rotation;</li>
 *   <li>{@code tick}: one real {@code InterpolationHandler.interpolate()}.</li>
 * </ul>
 * Output (args[1]) after every event, matching the old line shape:
 * {@code what xBits yBits zBits yRotBits xRotBits} in raw hex, where
 * {@code what} is {@code c} (case), {@code s} (snap/cancel because the
 * interpolation length is 0), {@code i} (interpolation started/retargeted),
 * {@code t} (tick while active) or {@code n} (tick while inactive).
 * The handler's entity hooks (movement deltas, passengers) remain out of
 * scope: the stand-in level answers {@code noCollision} true and the entity
 * moves only by interpolation.
 */
public final class VanillaSteppedInterpolationOracle {
    private static String hex(double v) {
        return Long.toHexString(Double.doubleToRawLongBits(v));
    }

    private static String hex(float v) {
        return Integer.toHexString(Float.floatToRawIntBits(v));
    }

    /** A level that never blocks the interpolation safety check. */
    static final class StubWorld extends ServerLevel {
        StubWorld() {
            super(null, null, null, null, null, null, null, false, 0L, List.of(), false, null);
        }

        @Override
        public boolean noCollision(Entity entity, AABB box) {
            return true;
        }
    }

    public static void main(String[] args) throws Exception {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        Class<?> unsafeClass = Class.forName("sun.misc.Unsafe");
        Field theUnsafe = unsafeClass.getDeclaredField("theUnsafe");
        theUnsafe.setAccessible(true);
        Object unsafe = theUnsafe.get(null);
        Method allocate = unsafeClass.getMethod("allocateInstance", Class.class);

        StubWorld world = (StubWorld) allocate.invoke(unsafe, StubWorld.class);
        Entity entity = null;
        InterpolationHandler handler = null;
        try (PrintWriter out = new PrintWriter(Files.newBufferedWriter(Path.of(args[1])))) {
            for (String line : Files.readAllLines(Path.of(args[0]))) {
                String[] f = line.trim().split(" ");
                String what;
                switch (f[0]) {
                    case "case" -> {
                        int steps = Integer.parseInt(f[1]);
                        Vec3 pos = new Vec3(Double.parseDouble(f[2]), Double.parseDouble(f[3]), Double.parseDouble(f[4]));
                        float yRot = Float.parseFloat(f[5]);
                        float xRot = Float.parseFloat(f[6]);
                        entity = new ArmorStand(EntityType.ARMOR_STAND, world);
                        entity.snapTo(pos, yRot, xRot);
                        handler = entity.getInterpolation();
                        handler.setInterpolationLength(steps);
                        what = "c";
                    }
                    case "move" -> {
                        String kind = f[1];
                        if (kind.equals("S")) {
                            throw new IllegalArgumentException("1.21.5 has no stepped PositionPath/PositionStep: " + line);
                        }
                        int i = 2;
                        Vec3 pos;
                        if (kind.equals("L")) {
                            pos = new Vec3(Double.parseDouble(f[i]), Double.parseDouble(f[i + 1]), Double.parseDouble(f[i + 2]));
                            i += 3;
                        } else if (kind.equals("N")) {
                            // Rotation-only move packet: ClientPacketListener passes entity.position().
                            pos = entity.position();
                        } else {
                            throw new IllegalArgumentException(line);
                        }
                        float yRot = entity.getYRot();
                        float xRot = entity.getXRot();
                        if (i < f.length && f[i].equals("R")) {
                            yRot = Float.parseFloat(f[i + 1]);
                            xRot = Float.parseFloat(f[i + 2]);
                        } else if (i < f.length && !f[i].equals("-")) {
                            throw new IllegalArgumentException(line);
                        }
                        // 1.21.5 ClientPacketListener.handleMoveEntity / handleEntityPositionSync
                        // routes moving entities through Entity.moveOrInterpolateTo, which calls
                        // the real InterpolationHandler.interpolateTo (or snaps when length is 0).
                        entity.moveOrInterpolateTo(pos, yRot, xRot);
                        what = handler.hasActiveInterpolation() ? "i" : "s";
                    }
                    case "tick" -> {
                        // The client tick calls InterpolationHandler.interpolate() while active.
                        if (handler.hasActiveInterpolation()) {
                            handler.interpolate();
                            what = "t";
                        } else {
                            handler.interpolate();
                            what = "n";
                        }
                    }
                    default -> throw new IllegalArgumentException(line);
                }
                out.println(what + " " + hex(entity.getX()) + " " + hex(entity.getY()) + " " + hex(entity.getZ())
                    + " " + hex(entity.getYRot()) + " " + hex(entity.getXRot()));
            }
        }
    }
}
