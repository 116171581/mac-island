/// <reference types="vite/client" />

interface ImportMetaEnv {
  /** `windows` / `macos` / `linux`; the Tauri CLI sets it for `tauri dev` and `tauri build`. */
  readonly TAURI_ENV_PLATFORM?: string;
  /** `x86_64` / `aarch64` / … of the target the app is packaged for. */
  readonly TAURI_ENV_ARCH?: string;
}
