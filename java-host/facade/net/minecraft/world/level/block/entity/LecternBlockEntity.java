package net.minecraft.world.level.block.entity;

import dev.horizon.facade.HorizonNbt;
import net.minecraft.core.BlockPos;
import net.minecraft.core.HolderLookup;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.block.state.BlockState;

/** FACADE LecternBlockEntity: the book and page from the snapshot's lectern payload. */
public class LecternBlockEntity extends BlockEntity {
    public static final int DATA_PAGE = 0;
    public static final int NUM_DATA = 1;
    public static final int SLOT_BOOK = 0;
    public static final int NUM_SLOTS = 1;
    private ItemStack book = ItemStack.EMPTY;
    private int page;

    public LecternBlockEntity(BlockPos pos, BlockState state) { super(null, pos, state); }
    protected LecternBlockEntity(BlockEntityType<?> type, BlockPos pos, BlockState state) { super(type, pos, state); }
    protected LecternBlockEntity() { super(); }

    public ItemStack getBook() { return this.book; }
    public boolean hasBook() { return !this.book.isEmpty(); }
    public void setBook(ItemStack stack) { this.book = stack != null ? stack : ItemStack.EMPTY; }
    public int getPage() { return this.page; }
    public boolean isEmpty() { return this.book.isEmpty(); }
    public void clearContent() { this.book = ItemStack.EMPTY; }

    public void horizon$configure(int page, ItemStack book) {
        this.page = page;
        this.book = book != null ? book : ItemStack.EMPTY;
    }

    @Override protected void loadAdditional(CompoundTag tag, HolderLookup.Provider provider) {
        super.loadAdditional(tag, provider);
        if (tag == null) return;
        ItemStack book = ItemStack.EMPTY;
        if (tag.contains("Book")) {
            try {
                book = ItemStack.parse(null, tag.getCompoundOrEmpty("Book")).orElse(ItemStack.EMPTY);
            } catch (Throwable ignored) {
                book = ItemStack.EMPTY;
            }
        }
        this.horizon$configure(tag.getIntOr("Page", this.page), book);
    }

    @Override protected void saveAdditional(CompoundTag tag, HolderLookup.Provider provider) {
        super.saveAdditional(tag, provider);
        ItemStack book = this.getBook();
        if (book != null && !book.isEmpty()) {
            HorizonNbt.putItem(tag, "Book", book);
            tag.putInt("Page", this.page);
        }
    }
}
