package app.tvio.watchedlately.core;

/**
 * Decides when the accounts are read: one read at a time, not again within a while unless
 * something changed, and once more if something changed while a read was under way.
 */
public final class Turns {
    private final long fresh;
    private boolean reading;
    private boolean again;
    private boolean ever;
    private long readAt;

    /** {@code fresh}: how long a read is good for, in milliseconds. */
    public Turns(long fresh) {
        this.fresh = fresh;
    }

    /** Whether to start a read now. {@code changed}: what was read before no longer holds. */
    public synchronized boolean start(long now, boolean changed) {
        if (reading) {
            again |= changed;
            return false;
        }
        // A clock put back, as a television's can be after it starts, doesn't hold up reads.
        if (!changed && ever && now >= readAt && now - readAt < fresh) {
            return false;
        }
        reading = true;
        return true;
    }

    /** A read has finished. Whether to read again straight away. */
    public synchronized boolean finish(long now) {
        ever = true;
        readAt = now;
        reading = again;
        again = false;
        return reading;
    }
}
