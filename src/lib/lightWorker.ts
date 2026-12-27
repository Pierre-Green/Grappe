// Lit et allège un modèle 3D à côté de la fenêtre, qui reste utilisable.
import { packLight, type LightRequest } from "./lightModel";

self.onmessage = async ({ data }: MessageEvent<LightRequest & { id: number }>) => {
  try {
    const light = await packLight(data);
    const buffers = [light.position, light.color, light.index, light.glb].map((a) => a.buffer as ArrayBuffer);
    self.postMessage({ id: data.id, light }, { transfer: buffers });
  } catch (e) {
    self.postMessage({ id: data.id, error: String(e) });
  }
};
