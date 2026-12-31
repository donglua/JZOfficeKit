import { AbortSignal, annotationCall, annotationCallAsync, annotationsSupported } from 'libjz_office_ohos.so';
import {
  ANNOTATIONS_DISABLED_MESSAGE,
  AnnotationRequest,
  buildCaptureDocxRequest,
  buildCapturePptxRequest,
  buildCaptureXlsxRequest,
  buildInsertRequest,
  buildLoadSidecarRequest,
  buildPdfAnchorRequest,
  buildRelocateRequest,
  buildReplyRequest,
  buildSaveSidecarRequest,
  buildSetStatusRequest,
  buildSoftDeleteRequest,
  buildUpdateBodyRequest
} from './OfficeAnnotationOps';

/**
 * HarmonyOS 批注 sidecar 与锚点薄 JSON 封装。
 * 预编译 HAR 默认关闭 `annotations` 特性以控制产物体积，调用前可通过 `isSupported()` 探测。
 */
export class OfficeAnnotations {
  /** 查询当前原生库是否启用了批注特性 */
  public static isSupported(): boolean {
    return annotationsSupported();
  }

  private static invokeSync(req: AnnotationRequest): string {
    if (!annotationsSupported() || annotationCall === undefined) {
      throw new Error(ANNOTATIONS_DISABLED_MESSAGE);
    }
    return annotationCall(req.op, req.args);
  }

  private static async invokeAsync(req: AnnotationRequest, signal?: AbortSignal): Promise<string> {
    if (!annotationsSupported() || annotationCallAsync === undefined) {
      throw new Error(ANNOTATIONS_DISABLED_MESSAGE);
    }
    return await annotationCallAsync(req.op, req.args, signal);
  }

  /** 同步读取 sidecar 文件并返回 JSON 字符串 */
  public static loadSidecarSync(sidecarPath: string): string {
    return OfficeAnnotations.invokeSync(buildLoadSidecarRequest(sidecarPath));
  }

  /** 异步读取 sidecar 文件并返回 JSON 字符串 */
  public static async loadSidecarAsync(sidecarPath: string, signal?: AbortSignal): Promise<string> {
    return await OfficeAnnotations.invokeAsync(buildLoadSidecarRequest(sidecarPath), signal);
  }

  /** 同步保存 sidecar JSON 字符串到指定路径 */
  public static saveSidecarSync(sidecarPath: string, sidecarJson: string): string {
    return OfficeAnnotations.invokeSync(buildSaveSidecarRequest(sidecarPath, sidecarJson));
  }

  /** 异步保存 sidecar JSON 字符串到指定路径 */
  public static async saveSidecarAsync(sidecarPath: string, sidecarJson: string, signal?: AbortSignal): Promise<string> {
    return await OfficeAnnotations.invokeAsync(buildSaveSidecarRequest(sidecarPath, sidecarJson), signal);
  }

  /** 同步捕获 DOCX 选区锚点并返回 JSON 字符串 */
  public static captureDocxAnchorSync(docPath: string, locatorJson: string, startChar: number, endChar: number): string {
    return OfficeAnnotations.invokeSync(buildCaptureDocxRequest(docPath, locatorJson, startChar, endChar));
  }

  /** 异步捕获 DOCX 选区锚点并返回 JSON 字符串 */
  public static async captureDocxAnchorAsync(
    docPath: string,
    locatorJson: string,
    startChar: number,
    endChar: number,
    signal?: AbortSignal
  ): Promise<string> {
    return await OfficeAnnotations.invokeAsync(buildCaptureDocxRequest(docPath, locatorJson, startChar, endChar), signal);
  }

  /** 同步捕获 XLSX 选区锚点并返回 JSON 字符串 */
  public static captureXlsxAnchorSync(docPath: string, locatorJson: string, startChar: number, endChar: number): string {
    return OfficeAnnotations.invokeSync(buildCaptureXlsxRequest(docPath, locatorJson, startChar, endChar));
  }

  /** 异步捕获 XLSX 选区锚点并返回 JSON 字符串 */
  public static async captureXlsxAnchorAsync(
    docPath: string,
    locatorJson: string,
    startChar: number,
    endChar: number,
    signal?: AbortSignal
  ): Promise<string> {
    return await OfficeAnnotations.invokeAsync(buildCaptureXlsxRequest(docPath, locatorJson, startChar, endChar), signal);
  }

  /** 同步捕获 PPTX 选区锚点并返回 JSON 字符串 */
  public static capturePptxAnchorSync(docPath: string, locatorJson: string, startChar: number, endChar: number): string {
    return OfficeAnnotations.invokeSync(buildCapturePptxRequest(docPath, locatorJson, startChar, endChar));
  }

  /** 异步捕获 PPTX 选区锚点并返回 JSON 字符串 */
  public static async capturePptxAnchorAsync(
    docPath: string,
    locatorJson: string,
    startChar: number,
    endChar: number,
    signal?: AbortSignal
  ): Promise<string> {
    return await OfficeAnnotations.invokeAsync(buildCapturePptxRequest(docPath, locatorJson, startChar, endChar), signal);
  }

  /** 同步重定位文档的 sidecar 批注锚点 */
  public static relocateAnnotationsSync(docPath: string, sidecarJson: string): string {
    return OfficeAnnotations.invokeSync(buildRelocateRequest(docPath, sidecarJson));
  }

  /** 异步重定位文档的 sidecar 批注锚点 */
  public static async relocateAnnotationsAsync(docPath: string, sidecarJson: string, signal?: AbortSignal): Promise<string> {
    return await OfficeAnnotations.invokeAsync(buildRelocateRequest(docPath, sidecarJson), signal);
  }

  /** 创建 PDF 批注锚点 JSON */
  public static createPdfAnchor(pageIndex: number, rectsJson: string, quote: string): string {
    return OfficeAnnotations.invokeSync(buildPdfAnchorRequest(pageIndex, rectsJson, quote));
  }

  /** 向 sidecar JSON 中插入一条批注 */
  public static insertAnnotation(sidecarJson: string, annotationJson: string): string {
    return OfficeAnnotations.invokeSync(buildInsertRequest(sidecarJson, annotationJson));
  }

  /** 更新指定批注正文 */
  public static updateAnnotationBody(sidecarJson: string, id: string, body: string, modifiedAt: string): string {
    return OfficeAnnotations.invokeSync(buildUpdateBodyRequest(sidecarJson, id, body, modifiedAt));
  }

  /** 向指定批注添加回复 */
  public static replyToAnnotation(sidecarJson: string, id: string, replyJson: string): string {
    return OfficeAnnotations.invokeSync(buildReplyRequest(sidecarJson, id, replyJson));
  }

  /** 更新指定批注状态 */
  public static setAnnotationStatus(sidecarJson: string, id: string, status: string, modifiedAt: string): string {
    return OfficeAnnotations.invokeSync(buildSetStatusRequest(sidecarJson, id, status, modifiedAt));
  }

  /** 软删除指定批注 */
  public static softDeleteAnnotation(sidecarJson: string, id: string, modifiedAt: string): string {
    return OfficeAnnotations.invokeSync(buildSoftDeleteRequest(sidecarJson, id, modifiedAt));
  }
}
