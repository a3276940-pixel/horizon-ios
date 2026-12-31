package net.minecraft.client.gui.components;

import java.util.function.Consumer;
import java.util.function.Predicate;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.network.chat.Component;

/**
 * FACADE EditBox: a working single-line text field (value, selection cursor, filter, max length, basic key and
 * char editing, and rendering through GuiGraphics). MaLiLib's GuiTextFieldGeneric extends this class.
 */
public class EditBox extends AbstractWidget {
    private final Font font;
    private String value = "";
    private int maxLength = 32;
    private Predicate<String> filter = s -> true;
    private Consumer<String> responder;
    private int cursorPos;
    private int textColor = 0xE0E0E0;
    private int textColorUneditable = 0x707070;
    private boolean editable = true;
    private boolean bordered = true;
    private boolean canLoseFocus = true;
    private String suggestion;

    public EditBox(Font font, int x, int y, int width, int height, Component message) {
        super(x, y, width, height, message);
        this.font = font;
    }

    public EditBox(Font font, int x, int y, int width, int height, EditBox source, Component message) {
        this(font, x, y, width, height, message);
        if (source != null) this.setValue(source.getValue());
    }

    public EditBox(Font font, int x, int y, Component message) {
        this(font, x, y, 150, 20, message);
    }

    public void setResponder(Consumer<String> responder) { this.responder = responder; }

    public void setValue(String value) {
        if (value == null) value = "";
        if (!this.filter.test(value)) return;
        this.value = value.length() > this.maxLength ? value.substring(0, this.maxLength) : value;
        this.cursorPos = Math.min(this.cursorPos, this.value.length());
        if (this.responder != null) this.responder.accept(this.value);
    }

    public String getValue() { return this.value; }
    public String getHighlighted() { return ""; }
    public void setFilter(Predicate<String> filter) { this.filter = filter == null ? s -> true : filter; }
    public void setMaxLength(int maxLength) {
        this.maxLength = Math.max(0, maxLength);
        if (this.value.length() > this.maxLength) this.setValue(this.value.substring(0, this.maxLength));
    }
    public int getMaxLength() { return this.maxLength; }
    public int getCursorPosition() { return this.cursorPos; }
    public void setCursorPosition(int pos) { this.cursorPos = Math.max(0, Math.min(pos, this.value.length())); }
    public boolean isBordered() { return this.bordered; }
    public void setBordered(boolean bordered) { this.bordered = bordered; }
    public void setTextColor(int color) { this.textColor = color; }
    public void setTextColorUneditable(int color) { this.textColorUneditable = color; }
    public boolean isEditable() { return this.editable; }
    public void setEditable(boolean editable) { this.editable = editable; }
    public void setCanLoseFocus(boolean canLoseFocus) { this.canLoseFocus = canLoseFocus; }
    public void setSuggestion(String suggestion) { this.suggestion = suggestion; }
    public int getInnerWidth() { return this.getWidth() - 8; }
    public void setHighlightPos(int pos) {}
    public void insertText(String text) {
        if (text == null || text.isEmpty()) return;
        String next = this.value.substring(0, this.cursorPos) + text + this.value.substring(this.cursorPos);
        if (!this.filter.test(next)) return;
        if (next.length() > this.maxLength) next = next.substring(0, this.maxLength);
        this.value = next;
        this.cursorPos = Math.min(this.cursorPos + text.length(), this.value.length());
        if (this.responder != null) this.responder.accept(this.value);
    }
    public void deleteChars(int count) {
        if (count <= 0) return;
        int start = Math.max(0, this.cursorPos - count);
        if (start == this.cursorPos) return;
        String next = this.value.substring(0, start) + this.value.substring(this.cursorPos);
        if (!this.filter.test(next)) return;
        this.value = next;
        this.cursorPos = start;
        if (this.responder != null) this.responder.accept(this.value);
    }

    @Override
    public void setFocused(boolean focused) {
        if (!this.canLoseFocus && this.isFocused() && !focused) return;
        super.setFocused(focused);
    }

    @Override
    public boolean charTyped(char codePoint, int modifiers) {
        if (!this.isFocused() || !this.editable || !isAllowedCharacter(codePoint)) return false;
        this.insertText(String.valueOf(codePoint));
        return true;
    }

    private static boolean isAllowedCharacter(char c) {
        return c >= ' ' && c != 127;
    }

    @Override
    public boolean keyPressed(int keyCode, int scanCode, int modifiers) {
        if (!this.isFocused()) return false;
        if (keyCode == 256 || keyCode == 257 || keyCode == 258) return false;
        if (!this.editable) return true;
        switch (keyCode) {
            case 259 -> { if (this.cursorPos > 0) { this.cursorPos--; this.deleteChars(1); } return true; }
            case 261 -> { if (this.cursorPos < this.value.length()) { String next = this.value.substring(0, this.cursorPos) + this.value.substring(this.cursorPos + 1); if (this.filter.test(next)) { this.value = next; if (this.responder != null) this.responder.accept(this.value); } } return true; }
            case 262 -> { this.cursorPos = Math.min(this.cursorPos + 1, this.value.length()); return true; }
            case 263 -> { this.cursorPos = Math.max(this.cursorPos - 1, 0); return true; }
            case 268 -> { this.cursorPos = 0; return true; }
            case 269 -> { this.cursorPos = this.value.length(); return true; }
            default -> { return true; }
        }
    }

    @Override
    protected void renderWidget(GuiGraphics g, int mouseX, int mouseY, float partialTick) {
        int x = this.getX(), y = this.getY(), w = this.getWidth(), h = this.getHeight();
        if (this.bordered) {
            g.fill(x - 1, y - 1, x + w + 1, y + h + 1, 0xFFA0A0A0);
            g.fill(x, y, x + w, y + h, 0xFF000000);
        }
        String shown = this.value;
        int color = this.editable ? this.textColor : this.textColorUneditable;
        if (shown.isEmpty() && !this.isFocused() && this.suggestion != null) {
            shown = this.suggestion;
            color = 0x808080;
        }
        int textY = y + (h - 8) / 2;
        g.drawString(this.font, shown, x + 4, textY, color, false);
        if (this.isFocused() && (System.currentTimeMillis() / 500 % 2 == 0)) {
            int cx = x + 4 + this.font.width(shown.substring(0, Math.min(this.cursorPos, shown.length())));
            g.fill(cx, textY - 1, cx + 1, textY + 9, 0xFFD0D0D0);
        }
    }
}
