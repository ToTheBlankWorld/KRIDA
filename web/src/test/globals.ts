type Stub = {
  target: Record<PropertyKey, unknown>;
  key: PropertyKey;
  descriptor: PropertyDescriptor | undefined;
};

const stubs: Stub[] = [];

/** Replaces a global for one test file and restores it with `unstubAllGlobals`. */
export function stubGlobal(name: string, value: unknown): void {
  const target = globalThis as unknown as Record<PropertyKey, unknown>;
  stubs.push({ target, key: name, descriptor: Object.getOwnPropertyDescriptor(target, name) });
  Object.defineProperty(target, name, { value, writable: true, configurable: true });
}

/** Restores every global replaced by `stubGlobal` in reverse order. */
export function unstubAllGlobals(): void {
  while (stubs.length > 0) {
    const stub = stubs.pop();
    if (stub === undefined) continue;
    if (stub.descriptor === undefined) {
      Reflect.deleteProperty(stub.target, stub.key);
    } else {
      Object.defineProperty(stub.target, stub.key, stub.descriptor);
    }
  }
}
