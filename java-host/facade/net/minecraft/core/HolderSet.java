package net.minecraft.core;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.HashSet;
import java.util.Iterator;
import java.util.List;
import java.util.Set;
import java.util.Spliterator;
import java.util.stream.Stream;

/**
 * FACADE HolderSet: vanilla's interface over a set of holders, with the list-backed Direct implementation the
 * recipe Ingredient stores in its {@code values} field. ItemScroller's ingredient mixin reads that field and
 * calls stream(), then maps each holder to an ItemStack when matching recipes.
 */
public interface HolderSet<T> extends Iterable<Holder<T>> {
    Stream<Holder<T>> stream();

    int size();

    Holder<T> get(int index);

    boolean contains(Holder<T> holder);

    boolean isBound();

    @Override
    Iterator<Holder<T>> iterator();

    static <T> HolderSet<T> empty() {
        return new Direct<T>(new ArrayList<Holder<T>>());
    }

    static <T> Direct<T> direct(List<? extends Holder<? extends T>> holders) {
        return new Direct<>(holders);
    }

    @SafeVarargs
    static <T> Direct<T> direct(Holder<T>... holders) {
        return new Direct<>(Arrays.asList(holders));
    }

    /** Vanilla's list-backed base: implements the collection methods in terms of {@link #contents()}. */
    abstract class ListBacked<T> implements HolderSet<T> {
        protected abstract List<Holder<T>> contents();

        @Override
        public int size() {
            return this.contents().size();
        }

        @Override
        public Iterator<Holder<T>> iterator() {
            return this.contents().iterator();
        }

        @Override
        public Spliterator<Holder<T>> spliterator() {
            return this.contents().spliterator();
        }

        @Override
        public Stream<Holder<T>> stream() {
            return this.contents().stream();
        }

        @Override
        public Holder<T> get(int index) {
            return this.contents().get(index);
        }

        @Override
        public boolean contains(Holder<T> holder) {
            return this.contents().contains(holder);
        }
    }

    /** Vanilla's direct (list of holders) implementation. */
    class Direct<T> extends ListBacked<T> {
        public static final Direct<?> EMPTY = new Direct<Object>(new ArrayList<Holder<Object>>());
        private final List<Holder<T>> contents;
        private final Set<Holder<T>> contentsSet;

        @SuppressWarnings("unchecked")
        public Direct(List<? extends Holder<? extends T>> holders) {
            List<Holder<T>> list = new ArrayList<>();
            if (holders != null) {
                for (Holder<? extends T> holder : holders) {
                    if (holder != null) list.add((Holder<T>) holder);
                }
            }
            this.contents = Collections.unmodifiableList(list);
            this.contentsSet = new HashSet<>(list);
        }

        @Override
        protected List<Holder<T>> contents() {
            return this.contents;
        }

        @Override
        public boolean isBound() {
            return true;
        }

        @Override
        public boolean contains(Holder<T> holder) {
            return holder != null && this.contentsSet.contains(holder);
        }
    }
}
