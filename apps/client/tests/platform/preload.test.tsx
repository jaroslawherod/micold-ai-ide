// The first render of a test file must not load modules: on a cold transform cache that ran inside the
// first test's 5 s and failed it on a starved machine (#3486).
import React from "react";
import { ActivityIndicator, Animated, FlatList, Pressable, ScrollView, Switch, Text, TextInput, View } from "react-native";
import { act, render } from "@testing-library/react-native";
import Index from "../../app/(app)/sessions";
import { renderWithApi } from "../support/renderWithApi";

jest.mock("expo-router", () => require("../support/mockRouter").expoRouter);

const loaded = () => Object.keys(require.cache);
const since = (before: string[]) => loaded().filter((m) => !before.includes(m));

it("loads no module during the first render of the home screen", async () => {
  const before = loaded();
  const { view } = renderWithApi(<Index />);
  await view;
  await act(async () => {});
  expect(since(before)).toEqual([]);
});

it("loads no module for the other components React Native loads on first use", async () => {
  const before = loaded();
  await render(
    <View>
      <ActivityIndicator />
      <Animated.Text>a</Animated.Text>
      <FlatList data={["b"]} renderItem={({ item }) => <Text>{item}</Text>} />
      <Pressable />
      <ScrollView />
      <Switch />
      <TextInput />
    </View>,
  );
  expect(since(before)).toEqual([]);
});
