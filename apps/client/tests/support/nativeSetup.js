// The native Jest project (component tests under Testing Library) runs in Node without a DOM; the
// locale store writes through `window.localStorage`, so give it an in-memory one.
// The desk keeps this window's coordinator in `window.sessionStorage` (#2989): the same.
const memoryStorage = () => {
  const data = new Map();
  return {
    getItem: (k) => (data.has(k) ? data.get(k) : null),
    setItem: (k, v) => void data.set(k, String(v)),
    removeItem: (k) => void data.delete(k),
    clear: () => data.clear(),
  };
};
global.localStorage = memoryStorage();
global.sessionStorage = memoryStorage();

// Reduced motion is on by default, as the app treats an unknown setting. StateIndicator's working
// pulse is an endless JS-driven Animated.loop: under Jest each frame re-renders every working row
// outside act() and logs a warning with a stack, so a test that renders the whole mock fixture (12
// working sessions) retained ~1.8 GB in one file and ran CI's Jest worker out of heap. A test that
// checks the pulse turns motion back on with `jest.spyOn(AccessibilityInfo, "isReduceMotionEnabled")`;
// `jest.restoreAllMocks()` returns to this default, since it is a plain assignment, not a spy.
const { AccessibilityInfo } = require("react-native");
AccessibilityInfo.isReduceMotionEnabled = () => Promise.resolve(true);
