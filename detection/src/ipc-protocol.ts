// HaramBlur System - Binary IPC Framing Protocol
// Copyright (C) HaramBlur System Contributors (AGPL-3.0-only)
//
// Request wire format:
//   [u32_le total_body_len][u32_le header_json_len][header_json_utf8][raw_rgb_bytes]
// Response wire format:
//   [u32_le json_len][json_utf8]

import type { IpcRequestHeader, IpcResponse } from './types.js';

export const MAX_IPC_FRAME_BYTES = 64 * 1024 * 1024; // 64 MiB safety cap

export function encodeRequestFrame(
  header: IpcRequestHeader,
  payload: Uint8Array = new Uint8Array(0),
): Buffer {
  const headerBytes = Buffer.from(JSON.stringify(header), 'utf8');
  const bodyLen = 4 + headerBytes.length + payload.length;
  const out = Buffer.allocUnsafe(4 + bodyLen);
  out.writeUInt32LE(bodyLen, 0);
  out.writeUInt32LE(headerBytes.length, 4);
  headerBytes.copy(out, 8);
  if (payload.length > 0) {
    Buffer.from(payload.buffer, payload.byteOffset, payload.byteLength).copy(
      out,
      8 + headerBytes.length,
    );
  }
  return out;
}

export function decodeRequestBody(body: Buffer): {
  header: IpcRequestHeader;
  payload: Buffer;
} {
  if (body.length < 4) {
    throw new Error(`Invalid IPC request body: length ${body.length} < 4`);
  }
  const headerLen = body.readUInt32LE(0);
  if (4 + headerLen > body.length) {
    throw new Error(
      `Invalid IPC header length ${headerLen} for body length ${body.length}`,
    );
  }
  const headerJson = body.subarray(4, 4 + headerLen).toString('utf8');
  const header = JSON.parse(headerJson) as IpcRequestHeader;
  const payload = body.subarray(4 + headerLen);
  return { header, payload };
}

export function encodeResponseFrame(response: IpcResponse): Buffer {
  const jsonBytes = Buffer.from(JSON.stringify(response), 'utf8');
  const out = Buffer.allocUnsafe(4 + jsonBytes.length);
  out.writeUInt32LE(jsonBytes.length, 0);
  jsonBytes.copy(out, 4);
  return out;
}

export function decodeResponseBody(body: Buffer): IpcResponse {
  return JSON.parse(body.toString('utf8')) as IpcResponse;
}

/**
 * Incremental length-prefixed frame reader (`[u32_le len][body]`) for streaming sockets.
 */
export class LengthPrefixedReader {
  private buffer: Buffer = Buffer.alloc(0);

  push(chunk: Buffer): Buffer[] {
    this.buffer =
      this.buffer.length === 0 ? chunk : Buffer.concat([this.buffer, chunk]);
    const frames: Buffer[] = [];

    while (this.buffer.length >= 4) {
      const bodyLen = this.buffer.readUInt32LE(0);
      if (bodyLen > MAX_IPC_FRAME_BYTES) {
        throw new Error(`IPC frame exceeds max size: ${bodyLen}`);
      }
      if (this.buffer.length < 4 + bodyLen) {
        break;
      }
      const body = this.buffer.subarray(4, 4 + bodyLen);
      frames.push(Buffer.from(body));
      this.buffer = this.buffer.subarray(4 + bodyLen);
    }

    return frames;
  }
}
