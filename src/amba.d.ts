export {};

type AmbaBridge = {
  home: string;
  root: string;
  startFileDrag?: (paths: string[]) => Promise<void>;
  takeFileDrop?: () => string[] | null;
  invoke: (cmd: string, args?: Record<string, unknown>) => Promise<unknown>;
  on: (eventName: string, handler: (payload: unknown) => void) => () => void;
};

declare global {
  interface Window {
    amba?: AmbaBridge;
  }
}
