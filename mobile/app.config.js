// Extends app.json. A Google Maps key is required for maps in Android release builds;
// without one the Map component shows a placeholder instead of crashing.
// Set GOOGLE_MAPS_ANDROID_API_KEY as an EAS environment variable (or in .env locally) to enable maps.
module.exports = ({ config }) => {
  const mapsKey = process.env.GOOGLE_MAPS_ANDROID_API_KEY;
  return {
    ...config,
    plugins: [
      ...(config.plugins ?? []),
      ...(mapsKey ? [['react-native-maps', { androidGoogleMapsApiKey: mapsKey }]] : []),
    ],
    extra: { ...config.extra, googleMapsAndroid: !!mapsKey },
  };
};
