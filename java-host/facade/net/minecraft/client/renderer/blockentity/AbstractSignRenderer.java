package net.minecraft.client.renderer.blockentity;

import com.mojang.blaze3d.vertex.PoseStack;
import java.util.List;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.Font;
import net.minecraft.client.renderer.MultiBufferSource;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.FormattedText;
import net.minecraft.network.chat.Style;
import net.minecraft.util.FormattedCharSequence;
import net.minecraft.world.level.block.entity.SignText;

/**
 * FACADE AbstractSignRenderer: keeps a renderSignText method whose lambda calls Font.split so
 * TweakerMore's disableSignTextLengthLimit mixin (target lambda$renderSignText$0 / Font.split)
 * finds its call site. The lambda uses a primitive-int functional interface so the generated
 * synthetic method has the vanilla descriptor (I, Component)FormattedCharSequence.
 */
public class AbstractSignRenderer {
    protected final Font font;

    public interface LineSplitter {
        FormattedCharSequence split(int line, Component component);
    }

    public AbstractSignRenderer() {
        Minecraft mc = Minecraft.getInstance();
        this.font = mc != null && mc.font != null ? mc.font : new Font(null, false);
    }

    protected void renderSignText(PoseStack poseStack, MultiBufferSource bufferSource, int packedLight, SignText text) {
        if (text == null) return;
        LineSplitter splitter = (line, component) -> {
            if (component == null) return FormattedCharSequence.forward("", Style.EMPTY);
            List<FormattedCharSequence> split = this.font.split((FormattedText) component, 90);
            if (split == null || split.isEmpty()) {
                return FormattedCharSequence.forward(component.getString(), Style.EMPTY);
            }
            int index = Math.max(0, Math.min(split.size() - 1, line));
            return split.get(index);
        };
        for (int i = 0; i < SignText.LINES; i++) {
            Component line = text.getMessage(i, false);
            if (line == null || line.getString().isEmpty()) continue;
            splitter.split(i, line);
        }
    }
}
