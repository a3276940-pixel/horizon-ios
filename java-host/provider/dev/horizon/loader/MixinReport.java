package dev.horizon.loader;

import org.spongepowered.asm.mixin.extensibility.IMixinConfig;
import org.spongepowered.asm.mixin.extensibility.IMixinErrorHandler;
import org.spongepowered.asm.mixin.extensibility.IMixinInfo;

import java.util.*;

/** Mixin error handler: every prepare/apply error is downgraded to a warning and recorded. */
public class MixinReport implements IMixinErrorHandler {
    public static final List<String> ERRORS = Collections.synchronizedList(new ArrayList<>());

    @Override public ErrorAction onPrepareError(IMixinConfig config, Throwable th, IMixinInfo mixin, ErrorAction action) {
        ERRORS.add("PREPARE\t" + config.getName() + "\t" + (mixin == null ? "-" : mixin.getClassName()) + "\t" + oneLine(th));
        return ErrorAction.WARN;
    }
    @Override public ErrorAction onApplyError(String target, Throwable th, IMixinInfo mixin, ErrorAction action) {
        ERRORS.add("APPLY\t" + target + "\t" + (mixin == null ? "-" : mixin.getClassName()) + "\t" + oneLine(th));
        return ErrorAction.WARN;
    }
    static String oneLine(Throwable t) {
        String s = t.getClass().getSimpleName() + ": " + t.getMessage();
        return s.replace('\n', ' ').replace('\t', ' ');
    }
}
