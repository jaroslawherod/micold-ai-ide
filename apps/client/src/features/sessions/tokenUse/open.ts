// The way to the page Token use (contracts/ui.md *Address and ways in*).
import type { TokenSubject } from "@micold/protocol";
import { useRouter } from "expo-router";
import { useCallback } from "react";

export function useOpenTokenUse(): (subject: TokenSubject) => void {
  const router = useRouter();
  return useCallback((subject: TokenSubject) => router.push({ pathname: "/token-use", params: { of: subject.kind, id: subject.id } } as never), [router]);
}
