import { File } from 'expo-file-system';

import { api, ApiError } from './client';
import type { MediaKind, PresignResponse } from './types';

/**
 * Upload a local file (file:// uri) straight to object storage with a presigned PUT,
 * and return the storage key to send to the API.
 */
export async function uploadFile(
  uri: string,
  kind: MediaKind,
  contentType: string,
): Promise<string> {
  const presign = await api<PresignResponse>('/uploads/presign', {
    method: 'POST',
    body: { kind, content_type: contentType },
  });
  // Stream the file's bytes natively. (fetch(uri).blob() as a body uploads a tiny placeholder
  // instead of the content on Android, so the file arrived empty.)
  const res = await new File(uri).upload(presign.upload_url, {
    httpMethod: 'PUT',
    headers: { 'Content-Type': contentType },
  });
  if (res.status < 200 || res.status >= 300) {
    throw new ApiError(res.status, 'UPLOAD_FAILED', 'Upload failed');
  }
  return presign.key;
}

export function guessContentType(uri: string, fallback: string): string {
  const ext = uri.split('?')[0]?.split('.').pop()?.toLowerCase();
  switch (ext) {
    case 'm4a':
      return 'audio/mp4';
    case 'aac':
      return 'audio/aac';
    case 'webm':
      return 'audio/webm';
    case 'jpg':
    case 'jpeg':
      return 'image/jpeg';
    case 'png':
      return 'image/png';
    case 'heic':
      return 'image/heic';
    case 'mp4':
      return 'video/mp4';
    case 'mov':
      return 'video/quicktime';
    default:
      return fallback;
  }
}
