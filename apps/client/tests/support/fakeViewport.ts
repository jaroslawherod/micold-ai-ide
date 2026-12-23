// An IntersectionObserver under Jest (#2370, #2557): nothing is near the screen until `scrollTo`.
// `install` it for a test that looks at deferred content; without it everything is mounted at once.
export function fakeViewport() {
  const watched = new Set<() => void>();
  const g = globalThis as { IntersectionObserver?: unknown };
  const before = g.IntersectionObserver;
  g.IntersectionObserver = class {
    private fire: () => void;
    constructor(callback: (entries: { isIntersecting: boolean }[]) => void) {
      this.fire = () => callback([{ isIntersecting: true }]);
    }
    observe() {
      watched.add(this.fire);
    }
    disconnect() {
      watched.delete(this.fire);
    }
  };
  return {
    /** Everything still waiting comes near the screen. */
    scrollToAll: () => [...watched].forEach((fire) => fire()),
    restore: () => {
      g.IntersectionObserver = before;
    },
  };
}
