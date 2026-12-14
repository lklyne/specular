// Exact-type helpers for exact.js. `Equal` compares by identity, not by
// assignability, so `any`, an optional key and a widened union all differ
// from the type they stand in for.
export type Equal<A, B> =
  (<T>() => T extends A ? 1 : 2) extends (<T>() => T extends B ? 1 : 2) ? true : false;
export type Expect<T extends true> = T;
