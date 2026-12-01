import { notifyPermission, pageHidden, requestNotifyPermission, showNotification } from "../../src/platform/notify";

const g = globalThis as { Notification?: unknown };

describe("notify", () => {
  const original = g.Notification;
  afterEach(() => {
    g.Notification = original;
  });

  it("reads unsupported without the API", async () => {
    delete g.Notification;
    expect(notifyPermission()).toBe("unsupported");
    expect(await requestNotifyPermission()).toBe("unsupported");
    expect(() => showNotification("t", "b")).not.toThrow();
  });

  it("falls back to the current permission when the request throws", async () => {
    g.Notification = { permission: "denied", requestPermission: () => Promise.reject(new Error("x")) };
    expect(await requestNotifyPermission()).toBe("denied");
  });

  it("shows when granted, focuses and calls onClick, and swallows a throwing constructor", () => {
    const made: { onclick?: () => void }[] = [];
    g.Notification = class {
      static permission = "granted";
      onclick?: () => void;
      constructor() {
        made.push(this);
      }
    };
    const click = jest.fn();
    showNotification("t", "b", click);
    made[0]?.onclick?.();
    expect(click).toHaveBeenCalled();

    g.Notification = class {
      static permission = "granted";
      constructor() {
        throw new Error("sw only");
      }
    };
    expect(() => showNotification("t", "b")).not.toThrow();
  });

  it("shows nothing when not granted; pageHidden reads visibility", () => {
    const made = jest.fn();
    g.Notification = Object.assign(made, { permission: "default" });
    showNotification("t", "b");
    expect(made).not.toHaveBeenCalled();
    expect(pageHidden()).toBe(false);
  });
});
