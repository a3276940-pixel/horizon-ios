package net.minecraft.client.model.geom;

import java.util.LinkedHashMap;
import java.util.Map;

/** FACADE MeshDefinition: minimal named root/child mesh definition tree. */
public class MeshDefinition {
    private final PartDefinition root = new PartDefinition();

    public PartDefinition getRoot() {
        return this.root;
    }

    public static class PartDefinition {
        private final Map<String, PartDefinition> children = new LinkedHashMap<>();

        public PartDefinition getChild(String name) {
            return this.children.computeIfAbsent(name, key -> new PartDefinition());
        }

        public PartDefinition addOrReplaceChild(String name, PartDefinition child) {
            if (child != null) this.children.put(name, child);
            return this;
        }
    }
}
