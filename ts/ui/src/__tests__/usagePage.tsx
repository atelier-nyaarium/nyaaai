import type { UsageAsk } from "@nyaaai/contract/shapes/usage";
import { useState } from "react";
import { Notice } from "../settings";
import { Usage } from "../usage";
import { mount } from "./mount";

function UsagePage({ tell }: { tell: (told: object) => void }) {
	const [saved, setSaved] = useState<UsageAsk | null>(null);
	return (
		<>
			<Notice />
			<Usage
				saved={saved}
				onChange={(ask) => {
					setSaved(ask);
					tell({ ask });
				}}
			/>
		</>
	);
}

mount((tell) => <UsagePage tell={tell} />);
