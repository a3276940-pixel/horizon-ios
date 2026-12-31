package net.minecraft.client;

import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;

/**
 * FACADE CommandHistory: the in-memory command history. Vanilla persists commands.history next to the game
 * directory; the facade host deliberately keeps it memory-only (no disk I/O during probes or a game run) while
 * preserving the field and method names TweakerMore's commandHistoryLimit mixin targets. {@link #addCommand(String)}
 * keeps the literal 50 cap that mixin rewrites.
 */
public class CommandHistory {
    private final Path commandsPath;
    private final List<String> lastCommands = new ArrayList<>();

    public CommandHistory() {
        this(Path.of("commands.history"));
    }

    public CommandHistory(Path commandsPath) {
        this.commandsPath = commandsPath != null ? commandsPath : Path.of("commands.history");
    }

    /** Probe accessor: the path the history would have used in a real client (never read or written). */
    public Path horizon$commandsPath() {
        return this.commandsPath;
    }

    public void addCommand(String command) {
        if (command == null || command.isEmpty()) return;
        this.lastCommands.remove(command);
        this.lastCommands.add(command);
        while (this.lastCommands.size() > 50) {
            this.lastCommands.removeFirst();
        }
    }

    /** Recent commands, oldest first. */
    public List<String> history() {
        return this.lastCommands;
    }

    /** Probe accessor: defensive copy of the history. */
    public List<String> horizon$historyCopy() {
        return new ArrayList<>(this.lastCommands);
    }
}
