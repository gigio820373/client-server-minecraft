package dev.cairn.admin;

import java.util.concurrent.Callable;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.ExecutionException;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.TimeoutException;
import java.util.concurrent.atomic.AtomicBoolean;
import org.bukkit.Bukkit;
import org.bukkit.Chunk;
import org.bukkit.World;
import org.bukkit.block.Block;
import org.bukkit.block.TileState;
import org.bukkit.plugin.Plugin;

/** Runs work on the server's thread, from threads that may wait for it. */
final class ServerTicks implements Edits.Ticks {
    private static final long CHUNK_SECONDS = 30;
    private final Plugin plugin;
    private World heldWorld;
    private int heldX;
    private int heldZ;
    private boolean holding;

    ServerTicks(Plugin plugin) {
        this.plugin = plugin;
    }

    /**
     * Work whose time ran out before it started never starts: the client has
     * already been told that it did not happen.
     */
    @Override
    public <T> T run(Callable<T> work, long deadline) throws Exception {
        if (Bukkit.isPrimaryThread()) {
            throw new IllegalStateException("would wait for itself");
        }
        CompletableFuture<T> result = new CompletableFuture<>();
        AtomicBoolean taken = new AtomicBoolean();
        if (!plugin.isEnabled()) {
            throw new Fail(Fail.Code.CANCELLED, "il server si sta fermando");
        }
        Bukkit.getScheduler().runTask(plugin, () -> {
            if (!taken.compareAndSet(false, true)) {
                return;
            }
            try {
                result.complete(work.call());
            } catch (Throwable e) {
                result.completeExceptionally(e);
            }
        });
        try {
            // Even without a deadline, a server that stops ticking is noticed.
            long wait = Math.min(deadline - System.currentTimeMillis(), 120_000);
            try {
                return result.get(Math.max(wait, 1), TimeUnit.MILLISECONDS);
            } catch (TimeoutException e) {
                if (taken.compareAndSet(false, true)) {
                    throw new Fail(Fail.Code.TIMEOUT, "il server è troppo occupato: non ho cambiato niente");
                }
                // It began just in time: its outcome is the true answer.
                return result.get(30, TimeUnit.SECONDS);
            }
        } catch (ExecutionException e) {
            if (e.getCause() instanceof Exception cause) {
                throw cause;
            }
            throw e;
        }
    }

    static World world(String name) {
        World world = Bukkit.getWorld(name);
        if (world == null) {
            throw new Fail(Fail.Code.NOT_FOUND, "il mondo " + name + " non è caricato");
        }
        return world;
    }

    @Override
    public synchronized void load(String name, int x, int z) throws Exception {
        World world = run(() -> world(name), System.currentTimeMillis() + 10_000);
        if (holding && world.equals(heldWorld) && x == heldX && z == heldZ) {
            return;
        }
        CompletableFuture<Chunk> loading =
                run(() -> world.getChunkAtAsync(x, z, false), System.currentTimeMillis() + 10_000);
        Chunk chunk;
        try {
            chunk = loading.get(CHUNK_SECONDS, TimeUnit.SECONDS);
        } catch (TimeoutException e) {
            throw new Fail(Fail.Code.TIMEOUT, "il server non riesce a caricare la zona");
        }
        release();
        if (chunk != null) {
            // Without a ticket it could be gone before the next tick.
            run(() -> world.addPluginChunkTicket(x, z, plugin), System.currentTimeMillis() + 10_000);
            heldWorld = world;
            heldX = x;
            heldZ = z;
            holding = true;
        }
    }

    @Override
    public synchronized void release() {
        if (!holding) {
            return;
        }
        holding = false;
        World world = heldWorld;
        int x = heldX;
        int z = heldZ;
        if (plugin.isEnabled()) {
            Bukkit.getScheduler().runTask(plugin, () -> world.removePluginChunkTicket(x, z, plugin));
        }
    }

    @Override
    public Edits.Blocks blocks(String name) {
        World world = world(name);
        return new Edits.Blocks() {
            private Block at(int x, int y, int z) {
                boolean there = y >= world.getMinHeight() && y < world.getMaxHeight() && world.isChunkLoaded(x >> 4, z >> 4);
                return there ? world.getBlockAt(x, y, z) : null;
            }

            @Override
            public String get(int x, int y, int z) {
                Block block = at(x, y, z);
                return block == null ? null : block.getBlockData().getAsString();
            }

            @Override
            public boolean holdsContent(int x, int y, int z) {
                Block block = at(x, y, z);
                // Chests, signs, heads, spawners: all have more than a state.
                return block != null && block.getState(false) instanceof TileState;
            }

            @Override
            public void set(int x, int y, int z, String state) {
                Block block = at(x, y, z);
                if (block != null) {
                    block.setBlockData(Bukkit.createBlockData(state), false);
                }
            }
        };
    }
}
