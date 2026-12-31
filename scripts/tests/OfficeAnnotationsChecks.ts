/**
 * 批注路由与参数校验检查（Node 22+ 直接执行，无需构建）：
 *   node scripts/tests/OfficeAnnotationsChecks.ts
 */
import assert from 'node:assert/strict';
import {
  ANNOTATION_OPS,
  ANNOTATIONS_DISABLED_MESSAGE,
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
  buildUpdateBodyRequest,
} from '../../viewer-ohos/src/main/ets/core/OfficeAnnotationOps.ts';

let checks = 0;
function checkEq<T>(actual: T, expected: T, label: string): void {
  checks++;
  assert.deepStrictEqual(actual, expected, label);
}
function checkThrows(fn: () => void, label: string): void {
  checks++;
  assert.throws(fn, label);
}

checkEq(ANNOTATIONS_DISABLED_MESSAGE, 'Annotations are disabled in this build', 'disabled message');
checkEq(buildLoadSidecarRequest('/a.json'), { op: ANNOTATION_OPS.SIDECAR_LOAD, args: ['/a.json'] }, 'load');
checkEq(buildSaveSidecarRequest('/a.json', '{}'), { op: ANNOTATION_OPS.SIDECAR_SAVE, args: ['/a.json', '{}'] }, 'save');
checkEq(buildCaptureDocxRequest('/d.docx', '{}', 1, 5), { op: ANNOTATION_OPS.CAPTURE_DOCX, args: ['/d.docx', '{}', '1', '5'] }, 'docx');
checkEq(buildCaptureXlsxRequest('/x.xlsx', '{}', 2, 6), { op: ANNOTATION_OPS.CAPTURE_XLSX, args: ['/x.xlsx', '{}', '2', '6'] }, 'xlsx');
checkEq(buildCapturePptxRequest('/p.pptx', '{}', 3, 7), { op: ANNOTATION_OPS.CAPTURE_PPTX, args: ['/p.pptx', '{}', '3', '7'] }, 'pptx');
checkEq(buildPdfAnchorRequest(0, '[[1,2,3,4]]', 'q'), { op: ANNOTATION_OPS.PDF_ANCHOR, args: ['0', '[[1,2,3,4]]', 'q'] }, 'pdf');
checkEq(buildInsertRequest('{}', '{"id":"1"}'), { op: ANNOTATION_OPS.INSERT, args: ['{}', '{"id":"1"}'] }, 'insert');
checkEq(buildUpdateBodyRequest('{}', '1', 'b', 't'), { op: ANNOTATION_OPS.UPDATE_BODY, args: ['{}', '1', 'b', 't'] }, 'update_body');
checkEq(buildReplyRequest('{}', '1', '{}'), { op: ANNOTATION_OPS.REPLY, args: ['{}', '1', '{}'] }, 'reply');
checkEq(buildSetStatusRequest('{}', '1', 'resolved', 't'), { op: ANNOTATION_OPS.SET_STATUS, args: ['{}', '1', 'resolved', 't'] }, 'set_status');
checkEq(buildSoftDeleteRequest('{}', '1', 't'), { op: ANNOTATION_OPS.SOFT_DELETE, args: ['{}', '1', 't'] }, 'soft_delete');
checkEq(buildRelocateRequest('/d.docx', '{}'), { op: ANNOTATION_OPS.RELOCATE, args: ['/d.docx', '{}'] }, 'relocate');

checkThrows(() => buildLoadSidecarRequest(''), 'empty sidecar path');
checkThrows(() => buildCaptureDocxRequest('/d.docx', '{}', -1, 5), 'negative startChar');
checkThrows(() => buildCaptureXlsxRequest('/x.xlsx', '{}', 0, 1.5), 'non-integer endChar');
checkThrows(() => buildPdfAnchorRequest(-1, '[]', ''), 'negative pageIndex');
checkThrows(() => buildUpdateBodyRequest('{}', '', 'b', 't'), 'empty id');

console.log(`OfficeAnnotationsChecks passed: ${checks}`);
