import { FirstProvider, Providers } from "../providers";
import { Notice } from "../settings";
import { mount } from "./mount";

mount((tell) => (
	<>
		<Notice />
		<Providers files={{ save: (text) => tell({ saved: text }), open: async () => window.prompt() }} />
		<FirstProvider onChecking={(checking) => tell({ checking })} />
	</>
));
