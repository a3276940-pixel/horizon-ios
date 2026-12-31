package net.minecraft.world.level.chunk;

import java.util.Arrays;

/**
 * FACADE DataLayer (Yarn: ChunkNibbleArray): a 16×16×16 nibble array, used for light data and by
 * Litematica's fake lighting provider ({@code new DataLayer(15)}).
 */
public class DataLayer {
    public static final int LAYER_COUNT = 16;
    public static final int LAYER_SIZE = 128;
    public static final int SIZE = 2048;
    private static final int NIBBLE_SIZE = 4;

    private final byte[] data;
    private final int defaultValue;

    public DataLayer() {
        this(0);
    }

    public DataLayer(int defaultValue) {
        this.defaultValue = defaultValue & 15;
        this.data = new byte[SIZE];
        this.fill(this.defaultValue);
    }

    public DataLayer(byte[] data) {
        this.defaultValue = 0;
        this.data = new byte[SIZE];
        if (data != null) System.arraycopy(data, 0, this.data, 0, Math.min(data.length, SIZE));
    }

    public int get(int x, int y, int z) {
        return this.get(this.getIndex(x, y, z));
    }

    public void set(int x, int y, int z, int value) {
        this.set(this.getIndex(x, y, z), value);
    }

    public int getIndex(int x, int y, int z) {
        return (y & 15) << 8 | (z & 15) << 4 | (x & 15);
    }

    public int get(int index) {
        if (index < 0 || index >= 4096) return 0;
        int i = this.getNibbleIndex(index);
        return (index & 1) == 0 ? this.data[i] & 15 : this.data[i] >> 4 & 15;
    }

    public void set(int index, int value) {
        if (index < 0 || index >= 4096) return;
        int i = this.getNibbleIndex(index);
        int v = value & 15;
        if ((index & 1) == 0) {
            this.data[i] = (byte) (this.data[i] & 240 | v);
        } else {
            this.data[i] = (byte) (this.data[i] & 15 | v << 4);
        }
    }

    public int getNibbleIndex(int index) {
        return index >> 1;
    }

    public int getByteIndex(int index) {
        return index >> 1;
    }

    public void fill(int value) {
        Arrays.fill(this.data, packFilled(value));
    }

    private static byte packFilled(int value) {
        int v = value & 15;
        return (byte) (v | v << 4);
    }

    public byte[] getData() {
        return this.data;
    }

    public DataLayer copy() {
        return new DataLayer(this.data.clone());
    }

    public boolean isDefinitelyHomogenous() {
        byte first = this.data[0];
        for (byte b : this.data) {
            if (b != first) return false;
        }
        return true;
    }

    public boolean isDefinitelyFilledWith(int value) {
        byte packed = packFilled(value);
        for (byte b : this.data) {
            if (b != packed) return false;
        }
        return true;
    }

    public boolean isEmpty() {
        for (byte b : this.data) {
            if (b != 0) return false;
        }
        return true;
    }

    public String layerToString(int y) {
        StringBuilder sb = new StringBuilder();
        for (int z = 0; z < 16; z++) {
            if (z > 0) sb.append('\n');
            for (int x = 0; x < 16; x++) {
                int v = this.get(x, y, z);
                sb.append(Character.forDigit(v & 15, 16));
            }
        }
        return sb.toString();
    }

    @Override
    public String toString() {
        return "DataLayer[default=" + this.defaultValue + "]";
    }
}
