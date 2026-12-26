package org.bukkit; public interface Tag<T extends Keyed> { Tag<Material> LOGS = null; Tag<Material> LEAVES = null; boolean isTagged(T item); }
