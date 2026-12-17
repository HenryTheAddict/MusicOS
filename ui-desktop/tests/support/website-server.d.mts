export function serveWebsite(): Promise<{ url: string; close(): Promise<void> }>;
