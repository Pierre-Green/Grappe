// Un montage d'exemple, une enceinte et un bumper, que le solveur place comme
// n'importe quelle grappe. Il montre une silhouette, jamais une charge.
import type { Cluster, Compartment, RiggingSupport } from "@/lib/types";

export const exampleCluster = (
  speakerModelId: string, bumperModelId: string, compartment: Compartment, support: RiggingSupport, barMountIndex: number | null = null,
): Cluster => ({
  id: ["exemple", speakerModelId, bumperModelId, compartment, support, barMountIndex].join("-"),
  name: "Exemple",
  speakerModelIds: [speakerModelId],
  compartment,
  joints: [],
  imposedTilt: null,
  pullBackAngle: null,
  pullBackEnabled: false,
  manualPullBackTensionN: null,
  rigging: { support, points: 1, barMountIndex },
  bumperModelId,
  bumperHeight: 0,
});
