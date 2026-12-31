package net.minecraft.client;

import java.util.function.Consumer;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.core.BlockPos;
import net.minecraft.nbt.CompoundTag;

/**
 * FACADE DebugQueryHandler: vanilla's NBT query transaction bookkeeping. Queries issued by mods are
 * tracked here; responses from the server are answered through handleResponse.
 */
public class DebugQueryHandler {
    private final ClientPacketListener connection;
    private int transactionId;
    private Consumer<CompoundTag> callback;

    public DebugQueryHandler(ClientPacketListener connection) {
        this.connection = connection;
    }

    public boolean handleResponse(int transactionId, CompoundTag tag) {
        if (this.callback != null && transactionId == this.transactionId) {
            Consumer<CompoundTag> callback = this.callback;
            this.callback = null;
            this.transactionId = -1;
            callback.accept(tag);
            return true;
        }
        return false;
    }

    public int startTransaction(Consumer<CompoundTag> callback) {
        this.transactionId = this.transactionId + 1 & 32767;
        this.callback = callback;
        return this.transactionId;
    }

    public void queryEntityTag(int entityId, Consumer<CompoundTag> callback) {
        this.startTransaction(callback);
    }

    public void queryBlockEntityTag(BlockPos pos, Consumer<CompoundTag> callback) {
        this.startTransaction(callback);
    }
}
