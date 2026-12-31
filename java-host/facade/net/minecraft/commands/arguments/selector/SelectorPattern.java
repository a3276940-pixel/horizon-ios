package net.minecraft.commands.arguments.selector;

import com.mojang.brigadier.StringReader;
import com.mojang.brigadier.exceptions.CommandSyntaxException;
import com.mojang.serialization.Codec;
import com.mojang.serialization.DataResult;

/**
 * FACADE SelectorPattern: vanilla's textual entity-selector pattern record. The record shape and
 * its string CODEC match vanilla so ComponentSerialization (selector text components) can
 * initialise and round-trip selector patterns; parse compiles the selector with the facade parser
 * and tolerates a syntax error by keeping the raw pattern with a null resolved selector.
 */
public record SelectorPattern(String pattern, EntitySelector resolved) {
    public static final Codec<SelectorPattern> CODEC =
        Codec.STRING.comapFlatMap(SelectorPattern::parse, SelectorPattern::pattern);

    public static DataResult<SelectorPattern> parse(String pattern) {
        if (pattern == null) {
            return DataResult.error(() -> "Selector pattern must not be null");
        }
        try {
            EntitySelector selector = new EntitySelectorParser(new StringReader(pattern)).parse();
            return DataResult.success(new SelectorPattern(pattern, selector));
        } catch (CommandSyntaxException | RuntimeException e) {
            return DataResult.success(new SelectorPattern(pattern, null));
        }
    }
}
