#!/usr/bin/env bash
# 编译 Rust 原生库并同步到 viewer-ohos（.so 与 index.d.ts）。
# 既可手动执行，也由 viewer-ohos/hvigorfile.ts 在每次构建前自动调用（cargo 增量编译，无改动时很快）。
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
NATIVE_DIR="${ROOT_DIR}/viewer-ohos/native"
HAR_DIR="${ROOT_DIR}/viewer-ohos"

export OHOS_NDK_HOME="${OHOS_NDK_HOME:-/Applications/DevEco-Studio.app/Contents/sdk/default/openharmony}"
export PATH="${HOME}/.cargo/bin:${PATH}"

echo "==> Building jz-office-ohos via ohrs..."
cd "${NATIVE_DIR}"
ARCH_ARGS=(-a arm64 -a x64)
if [[ "${OHOS_BUILD_ARM32:-0}" == "1" ]]; then
    ARCH_ARGS+=(-a arm)
fi
# 通过 OHOS_ANNOTATIONS=1 可按需透传 --features annotations（默认关闭；避免 bash 3.2 set -u 下空数组展开报错）
if [[ "${OHOS_ANNOTATIONS:-0}" == "1" ]]; then
    ohrs build --release "${ARCH_ARGS[@]}" -- --features annotations
else
    ohrs build --release "${ARCH_ARGS[@]}"
fi

sync_so() {
    local abi="$1"
    local src="${NATIVE_DIR}/dist/${abi}/libjz_office_ohos.so"
    local dst="${HAR_DIR}/libs/${abi}/libjz_office_ohos.so"
    [[ -f "${src}" ]] || return 0
    mkdir -p "${HAR_DIR}/libs/${abi}"
    if ! cmp -s "${src}" "${dst}"; then
        cp -f "${src}" "${dst}"
        echo "    synced ${abi}"
    fi
}
sync_so arm64-v8a
sync_so x86_64
if [[ "${OHOS_BUILD_ARM32:-0}" == "1" ]]; then
    sync_so armeabi-v7a
fi

TYPES_DIR="${HAR_DIR}/src/main/cpp/types/libjz_office_ohos"
mkdir -p "${TYPES_DIR}"
TMP_D_TS="$(mktemp "${TMPDIR:-/tmp}/jz-office-ohos-index.XXXXXX")"
trap 'rm -f "${TMP_D_TS:-}"' EXIT

# ohrs 在 OHOS_ANNOTATIONS=1 下会生成非空 function 声明；统一剥离并追加可空 const 声明，保证 ON/OFF 构建产物一致
awk '
{
    lines[NR] = $0
}
END {
    for (i = 1; i <= NR; i++) {
        if (lines[i] ~ /^export declare (function|const) annotationCall(Async)?([^A-Za-z0-9_]|$)/) {
            skip[i] = 1
            if (i > 1 && lines[i - 1] ~ /^[[:space:]]*\/\*\*.*\*\/[[:space:]]*$/) {
                skip[i - 1] = 1
            }
        }
    }
    printed_any = 0
    pending_blank = 0
    for (i = 1; i <= NR; i++) {
        if (skip[i]) {
            continue
        }
        if (lines[i] ~ /^[[:space:]]*$/) {
            if (printed_any) {
                pending_blank = 1
            }
        } else {
            if (pending_blank) {
                print ""
            }
            print lines[i]
            printed_any = 1
            pending_blank = 0
        }
    }
}
' "${NATIVE_DIR}/dist/index.d.ts" > "${TMP_D_TS}"

cat >> "${TMP_D_TS}" <<'EOF'

/** 同步批注分发入口（仅在启用 annotations 特性时导出） */
export declare const annotationCall: ((op: string, args: Array<string>) => string) | undefined

/** 异步批注分发入口（仅在启用 annotations 特性时导出，通过 libuv Worker 线程池执行） */
export declare const annotationCallAsync: ((op: string, args: Array<string>, abortSignal?: AbortSignal | undefined | null) => Promise<string>) | undefined

EOF

if ! cmp -s "${TMP_D_TS}" "${TYPES_DIR}/index.d.ts"; then
    cp -f "${TMP_D_TS}" "${TYPES_DIR}/index.d.ts"
fi
