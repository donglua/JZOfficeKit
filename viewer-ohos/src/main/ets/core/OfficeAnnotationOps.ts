/**
 * HarmonyOS 批注操作路由与参数校验（纯 TypeScript，兼容 Node 22+ 与 ArkTS 严格模式）。
 */

/** 原生库未启用 annotations 特性时抛出的固定错误文案 */
export const ANNOTATIONS_DISABLED_MESSAGE: string = 'Annotations are disabled in this build';

/** 批注操作名称映射接口（避免 ArkTS 禁止无接口对象字面量与 as const） */
export interface AnnotationOpsMap {
  readonly SIDECAR_LOAD: string;
  readonly SIDECAR_SAVE: string;
  readonly CAPTURE_DOCX: string;
  readonly CAPTURE_XLSX: string;
  readonly CAPTURE_PPTX: string;
  readonly PDF_ANCHOR: string;
  readonly INSERT: string;
  readonly UPDATE_BODY: string;
  readonly REPLY: string;
  readonly SET_STATUS: string;
  readonly SOFT_DELETE: string;
  readonly RELOCATE: string;
}

/** 固定 12 个批注操作名常量表 */
export const ANNOTATION_OPS: AnnotationOpsMap = {
  SIDECAR_LOAD: 'sidecar_load',
  SIDECAR_SAVE: 'sidecar_save',
  CAPTURE_DOCX: 'capture_docx',
  CAPTURE_XLSX: 'capture_xlsx',
  CAPTURE_PPTX: 'capture_pptx',
  PDF_ANCHOR: 'pdf_anchor',
  INSERT: 'insert',
  UPDATE_BODY: 'update_body',
  REPLY: 'reply',
  SET_STATUS: 'set_status',
  SOFT_DELETE: 'soft_delete',
  RELOCATE: 'relocate',
};

/** NAPI 批注分发请求载体 */
export interface AnnotationRequest {
  op: string;
  args: string[];
}

function requireNonEmpty(value: string, name: string): string {
  if (!value) {
    throw new Error(`${name} cannot be empty`);
  }
  return value;
}

function requireNonNegativeInt(value: number, name: string): string {
  if (!Number.isInteger(value) || value < 0) {
    throw new Error(`${name} must be a non-negative integer: ${value}`);
  }
  return String(value);
}

/** 构造加载 sidecar 请求 */
export function buildLoadSidecarRequest(sidecarPath: string): AnnotationRequest {
  return { op: ANNOTATION_OPS.SIDECAR_LOAD, args: [requireNonEmpty(sidecarPath, 'sidecarPath')] };
}

/** 构造保存 sidecar 请求 */
export function buildSaveSidecarRequest(sidecarPath: string, sidecarJson: string): AnnotationRequest {
  return {
    op: ANNOTATION_OPS.SIDECAR_SAVE,
    args: [requireNonEmpty(sidecarPath, 'sidecarPath'), requireNonEmpty(sidecarJson, 'sidecarJson')],
  };
}

function buildCaptureRequest(
  op: string,
  docPath: string,
  locatorJson: string,
  startChar: number,
  endChar: number
): AnnotationRequest {
  return {
    op,
    args: [
      requireNonEmpty(docPath, 'docPath'),
      requireNonEmpty(locatorJson, 'locatorJson'),
      requireNonNegativeInt(startChar, 'startChar'),
      requireNonNegativeInt(endChar, 'endChar'),
    ],
  };
}

/** 构造捕获 DOCX 选区锚点请求 */
export function buildCaptureDocxRequest(
  docPath: string,
  locatorJson: string,
  startChar: number,
  endChar: number
): AnnotationRequest {
  return buildCaptureRequest(ANNOTATION_OPS.CAPTURE_DOCX, docPath, locatorJson, startChar, endChar);
}

/** 构造捕获 XLSX 选区锚点请求 */
export function buildCaptureXlsxRequest(
  docPath: string,
  locatorJson: string,
  startChar: number,
  endChar: number
): AnnotationRequest {
  return buildCaptureRequest(ANNOTATION_OPS.CAPTURE_XLSX, docPath, locatorJson, startChar, endChar);
}

/** 构造捕获 PPTX 选区锚点请求 */
export function buildCapturePptxRequest(
  docPath: string,
  locatorJson: string,
  startChar: number,
  endChar: number
): AnnotationRequest {
  return buildCaptureRequest(ANNOTATION_OPS.CAPTURE_PPTX, docPath, locatorJson, startChar, endChar);
}

/** 构造创建 PDF 锚点请求 */
export function buildPdfAnchorRequest(
  pageIndex: number,
  rectsJson: string,
  quote: string
): AnnotationRequest {
  return {
    op: ANNOTATION_OPS.PDF_ANCHOR,
    args: [
      requireNonNegativeInt(pageIndex, 'pageIndex'),
      requireNonEmpty(rectsJson, 'rectsJson'),
      quote,
    ],
  };
}

/** 构造插入批注请求 */
export function buildInsertRequest(sidecarJson: string, annotationJson: string): AnnotationRequest {
  return {
    op: ANNOTATION_OPS.INSERT,
    args: [requireNonEmpty(sidecarJson, 'sidecarJson'), requireNonEmpty(annotationJson, 'annotationJson')],
  };
}

/** 构造更新批注正文请求 */
export function buildUpdateBodyRequest(
  sidecarJson: string,
  id: string,
  body: string,
  modifiedAt: string
): AnnotationRequest {
  return {
    op: ANNOTATION_OPS.UPDATE_BODY,
    args: [
      requireNonEmpty(sidecarJson, 'sidecarJson'),
      requireNonEmpty(id, 'id'),
      body,
      requireNonEmpty(modifiedAt, 'modifiedAt'),
    ],
  };
}

/** 构造添加批注回复请求 */
export function buildReplyRequest(sidecarJson: string, id: string, replyJson: string): AnnotationRequest {
  return {
    op: ANNOTATION_OPS.REPLY,
    args: [
      requireNonEmpty(sidecarJson, 'sidecarJson'),
      requireNonEmpty(id, 'id'),
      requireNonEmpty(replyJson, 'replyJson'),
    ],
  };
}

/** 构造更新批注状态请求 */
export function buildSetStatusRequest(
  sidecarJson: string,
  id: string,
  status: string,
  modifiedAt: string
): AnnotationRequest {
  return {
    op: ANNOTATION_OPS.SET_STATUS,
    args: [
      requireNonEmpty(sidecarJson, 'sidecarJson'),
      requireNonEmpty(id, 'id'),
      requireNonEmpty(status, 'status'),
      requireNonEmpty(modifiedAt, 'modifiedAt'),
    ],
  };
}

/** 构造软删除批注请求 */
export function buildSoftDeleteRequest(
  sidecarJson: string,
  id: string,
  modifiedAt: string
): AnnotationRequest {
  return {
    op: ANNOTATION_OPS.SOFT_DELETE,
    args: [
      requireNonEmpty(sidecarJson, 'sidecarJson'),
      requireNonEmpty(id, 'id'),
      requireNonEmpty(modifiedAt, 'modifiedAt'),
    ],
  };
}

/** 构造重定位整份 sidecar 批注锚点请求 */
export function buildRelocateRequest(docPath: string, sidecarJson: string): AnnotationRequest {
  return {
    op: ANNOTATION_OPS.RELOCATE,
    args: [requireNonEmpty(docPath, 'docPath'), requireNonEmpty(sidecarJson, 'sidecarJson')],
  };
}
