// React Native loads its components (and Expo its URL) on first use, which is the first render: inside
// the first test's 5 s, where a cold transform cache (every CI run) makes Babel transform them too, and
// a starved machine ran out of time (#3486, #3467). Reading them here loads them while the file loads,
// outside any test's timer. tests/platform/preload.test.tsx fails when a first render loads something
// this file does not.
const RN = require("react-native");
void [
  RN.ActivityIndicator,
  RN.Animated.Text,
  RN.Animated.View,
  RN.BackHandler,
  RN.FlatList,
  RN.Pressable,
  RN.ScrollView,
  RN.Switch,
  RN.Text,
  RN.TextInput,
  RN.View,
  RN.useWindowDimensions,
];
// The renderer loads these when it makes its first host element.
require("react-native/Libraries/ReactNative/ReactFabricPublicInstance/ReactFabricPublicInstance");
require("react-native/Libraries/ReactNative/ReactFabricPublicInstance/ReactNativeAttributePayload");
new URL("http://preload.invalid");
