package net.minecraft.world.entity.projectile;

import java.util.List;
import java.util.function.Predicate;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.level.Level;
import net.minecraft.world.phys.AABB;
import net.minecraft.world.phys.EntityHitResult;
import net.minecraft.world.phys.Vec3;

/**
 * FACADE ProjectileUtil: vanilla's entity pick raycast over Horizon's entity snapshot.
 * {@code getEntityHitResult(Entity, Vec3, Vec3, AABB, Predicate, double)} is the site Tweakeroo and
 * TweakerMore wrap in GameRenderer.pick.
 */
public final class ProjectileUtil {
    /** Candidate boxes are grown by this radius; vanilla's default Entity.getPickRadius() is 0 with 0.3 expansion. */
    private static final double HORIZON_PICK_RADIUS = 0.3;

    private ProjectileUtil() {}

    public static EntityHitResult getEntityHitResult(Entity entity, Vec3 start, Vec3 end, AABB box, Predicate<Entity> predicate, double maxDistanceSq) {
        if (entity == null || start == null || end == null || box == null) return null;
        Level level = entity.level();
        if (level == null) return null;
        Predicate<Entity> filter = predicate != null ? predicate : e -> true;
        List<Entity> candidates = level.getEntities(entity, box, filter);
        if (candidates == null || candidates.isEmpty()) return null;
        double dx = end.x - start.x;
        double dy = end.y - start.y;
        double dz = end.z - start.z;
        Entity best = null;
        Vec3 bestHit = null;
        double bestDistSq = Double.POSITIVE_INFINITY;
        for (Entity candidate : candidates) {
            if (candidate == null || candidate == entity) continue;
            if (candidate.isRemoved() || candidate.isSpectator()) continue;
            if (!filter.test(candidate)) continue;
            AABB candidateBox = candidate.getBoundingBox();
            if (candidateBox == null) continue;
            AABB expanded = candidateBox.inflate(HORIZON_PICK_RADIUS);
            double t = horizon$clipT(start, end, expanded);
            if (Double.isNaN(t)) continue;
            Vec3 hit = new Vec3(start.x + dx * t, start.y + dy * t, start.z + dz * t);
            double hx = hit.x - start.x;
            double hy = hit.y - start.y;
            double hz = hit.z - start.z;
            double distSq = hx * hx + hy * hy + hz * hz;
            if (!(distSq <= maxDistanceSq)) continue;
            if (best == null || distSq < bestDistSq || (distSq == bestDistSq && candidate.getId() < best.getId())) {
                best = candidate;
                bestHit = hit;
                bestDistSq = distSq;
            }
        }
        return best == null ? null : new EntityHitResult(best, bestHit);
    }

    /** Slab ray/segment-AABB intersection: earliest t in [0, 1], or NaN on a miss. A start inside the box gives t = 0. */
    private static double horizon$clipT(Vec3 start, Vec3 end, AABB box) {
        double tMin = 0.0;
        double tMax = 1.0;
        double dx = end.x - start.x;
        double dy = end.y - start.y;
        double dz = end.z - start.z;
        if (Math.abs(dx) < 1.0E-12) {
            if (start.x < box.minX || start.x > box.maxX) return Double.NaN;
        } else {
            double inv = 1.0 / dx;
            double t1 = (box.minX - start.x) * inv;
            double t2 = (box.maxX - start.x) * inv;
            if (t1 > t2) { double tmp = t1; t1 = t2; t2 = tmp; }
            if (t1 > tMin) tMin = t1;
            if (t2 < tMax) tMax = t2;
            if (tMin > tMax) return Double.NaN;
        }
        if (Math.abs(dy) < 1.0E-12) {
            if (start.y < box.minY || start.y > box.maxY) return Double.NaN;
        } else {
            double inv = 1.0 / dy;
            double t1 = (box.minY - start.y) * inv;
            double t2 = (box.maxY - start.y) * inv;
            if (t1 > t2) { double tmp = t1; t1 = t2; t2 = tmp; }
            if (t1 > tMin) tMin = t1;
            if (t2 < tMax) tMax = t2;
            if (tMin > tMax) return Double.NaN;
        }
        if (Math.abs(dz) < 1.0E-12) {
            if (start.z < box.minZ || start.z > box.maxZ) return Double.NaN;
        } else {
            double inv = 1.0 / dz;
            double t1 = (box.minZ - start.z) * inv;
            double t2 = (box.maxZ - start.z) * inv;
            if (t1 > t2) { double tmp = t1; t1 = t2; t2 = tmp; }
            if (t1 > tMin) tMin = t1;
            if (t2 < tMax) tMax = t2;
            if (tMin > tMax) return Double.NaN;
        }
        return tMin;
    }
}
