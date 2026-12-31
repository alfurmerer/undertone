import { useEffect, useState } from "react";
import { errorText } from "@/services/api";

export interface Async<T> {
  data: T | null;
  error: string | null;
  loading: boolean;
}

/** Runs `load` when `deps` change, keeping the old result until the new one. */
export function useAsync<T>(load: () => Promise<T>, deps: unknown[]): Async<T> {
  const [state, setState] = useState<Async<T>>({ data: null, error: null, loading: true });
  useEffect(() => {
    let current = true;
    setState((s) => ({ ...s, loading: true }));
    load().then(
      (data) => current && setState({ data, error: null, loading: false }),
      (e) => current && setState((s) => ({ ...s, error: errorText(e), loading: false })),
    );
    return () => {
      current = false;
    };
  }, deps);
  return state;
}

/** `value`, once it has stopped changing for `ms`. */
export function useDebounced<T>(value: T, ms: number): T {
  const [settled, setSettled] = useState(value);
  useEffect(() => {
    const timer = setTimeout(() => setSettled(value), ms);
    return () => clearTimeout(timer);
  }, [value, ms]);
  return settled;
}
