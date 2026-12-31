package net.minecraft.client.renderer.culling;

import net.minecraft.world.level.levelgen.structure.BoundingBox;
import net.minecraft.world.phys.AABB;
import org.joml.FrustumIntersection;
import org.joml.Matrix4f;
import org.joml.Vector4f;

/**
 * FACADE Frustum (Yarn: Frustum): a JOML FrustumIntersection over projection * position matrix with the camera
 * translation separated, as vanilla does. Mods use isVisible(AABB) after LevelRenderer.setupRender/prepare.
 */
public class Frustum {
    public static final int OFFSET_STEP = 4;
    private final FrustumIntersection intersection = new FrustumIntersection();
    private final Matrix4f matrix = new Matrix4f();
    private final Vector4f viewVector = new Vector4f();
    private double camX;
    private double camY;
    private double camZ;

    public Frustum(Matrix4f positionMatrix, Matrix4f projectionMatrix) {
        this.calculateFrustum(positionMatrix, projectionMatrix);
    }

    public Frustum(Frustum other) {
        this.matrix.set(other.matrix);
        this.intersection.set(other.matrix);
        this.viewVector.set(other.viewVector);
        this.camX = other.camX;
        this.camY = other.camY;
        this.camZ = other.camZ;
    }

    public Frustum offsetToFullyIncludeCameraCube(int offset) {
        return new Frustum(this);
    }

    public void prepare(double camX, double camY, double camZ) {
        this.camX = camX;
        this.camY = camY;
        this.camZ = camZ;
        this.viewVector.set((float) -camX, (float) -camY, (float) -camZ, 1.0F);
    }

    public void calculateFrustum(Matrix4f positionMatrix, Matrix4f projectionMatrix) {
        this.matrix.set(projectionMatrix != null ? projectionMatrix : new Matrix4f());
        if (positionMatrix != null) this.matrix.mul(positionMatrix);
        this.intersection.set(this.matrix);
    }

    public boolean isVisible(AABB box) {
        if (box == null) return false;
        return this.intersection.testAab(
            (float) (box.minX - this.camX), (float) (box.minY - this.camY), (float) (box.minZ - this.camZ),
            (float) (box.maxX - this.camX), (float) (box.maxY - this.camY), (float) (box.maxZ - this.camZ));
    }

    public int cubeInFrustum(BoundingBox box) {
        if (box == null) return -1;
        return this.cubeInFrustum(box.minX(), box.minY(), box.minZ(), box.maxX() + 1, box.maxY() + 1, box.maxZ() + 1);
    }

    public int cubeInFrustum(double minX, double minY, double minZ, double maxX, double maxY, double maxZ) {
        boolean visible = this.intersection.testAab(
            (float) (minX - this.camX), (float) (minY - this.camY), (float) (minZ - this.camZ),
            (float) (maxX - this.camX), (float) (maxY - this.camY), (float) (maxZ - this.camZ));
        return visible ? 0 : -1;
    }

    public Vector4f[] getFrustumPoints() {
        Vector4f[] points = new Vector4f[8];
        Matrix4f inverse = new Matrix4f(this.matrix).invert();
        int i = 0;
        for (int x = -1; x <= 1; x += 2) {
            for (int y = -1; y <= 1; y += 2) {
                for (int z = -1; z <= 1; z += 2) {
                    Vector4f point = new Vector4f(x, y, z, 1.0F).mul(inverse);
                    if (point.w != 0.0F) {
                        point.x /= point.w;
                        point.y /= point.w;
                        point.z /= point.w;
                        point.w = 1.0F;
                    }
                    points[i++] = point;
                }
            }
        }
        return points;
    }

    public double getCamX() { return this.camX; }
    public double getCamY() { return this.camY; }
    public double getCamZ() { return this.camZ; }
}
