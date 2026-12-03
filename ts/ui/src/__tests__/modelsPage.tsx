import { useState } from "react";
import { BrowseModels, type BrowserState, ModelBrowser } from "../modelBrowser";
import { ModelPicks, ModelsTable, ZdrOnly } from "../models";
import { Notice } from "../settings";
import { mount } from "./mount";

const USES = [
	{ use: "chat", label: "Talk" },
	{ use: "compaction", label: "Summary" },
];

function Page() {
	const [browser, setBrowser] = useState<BrowserState | null>(null);
	if (browser !== null) return <ModelBrowser state={browser} onChange={setBrowser} onBack={() => setBrowser(null)} />;
	return (
		<>
			<Notice />
			<ZdrOnly />
			<ModelPicks uses={USES} />
			<ModelsTable />
			<BrowseModels onOpen={setBrowser} />
		</>
	);
}

mount(() => <Page />);
